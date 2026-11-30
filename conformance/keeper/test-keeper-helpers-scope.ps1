#Requires -Version 7
# A conformance check under D34 for the keeper's own conformance helpers (conformance/keeper/keeper-common.ps1), a process tool and not product (D28). It starts no keeper. See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# CHECKS E1.0-T02-S01 (card #0293, from #0190): the keeper's conformance helpers read and end only the
# processes of the case that started them. Terry's own ssh sessions are processes of no case, and a PID
# read from a log can be reused by an unrelated process. The rules, from the story and the pin
# T02-S01-P1:
# - A root is a System.Diagnostics.Process the case started (handle taken) or the object that
#   New-OwnRoot -Id <int> -StartTime <datetime> makes.
# - Get-HolderProcesses -Root <root> and Get-RunProcesses -Root <root> find only the root's
#   descendants, by parent PID and creation time.
# - The process snapshot is Get-CimInstance -ClassName Win32_Process -Property
#   ProcessId,ParentProcessId,CreationDate and nothing more. A command line is read only for a process
#   already in the root's tree, one at a time, with -Filter "ProcessId=<n>" -Property
#   ProcessId,CreationDate,CommandLine.
# - Stop-OwnTree -Roots <object[]> [-SparingHolders]: a bare PID (an int, or a string of digits) throws a
#   message that starts "Stop-OwnTree refuses a PID alone"; a root whose live creation time differs from
#   the one passed by 1 ms or more is neither ended nor walked. A root is checked before anything is
#   ended, so a bare PID beside a valid root refuses the whole call. A StartTime of Kind Local is the
#   instant it names, read as the helper does (B10's comment says which outcome it asserts).
# - Stop-RunProcesses ends the run's roots as roots, each with its creation time, never by its PID alone:
#   a registered root whose creation time differs from the live one is not ended (R13; D04, R17).
#
# HOW IT SHOWS THEM. The case starts a decoy, a process whose command line passes Test-HolderLine and
# which the case started directly, so it is no descendant of any root; and a root with one holder-shaped
# child. A function named Get-CimInstance, defined here after keeper-common.ps1 is loaded, shadows the
# cmdlet for the helpers: it forwards every call to the real cmdlet and records the call's -Filter and
# -Property, and a case may have it rewrite the parent PID of the decoy in an unfiltered snapshot, so that
# the decoy looks like a child of the root that was created before the root (a reused PID's signature).
# A case asserts on the recorded calls and on which processes are still running, never on a command line.
#
# THE ADAPTER. Invoke-ScopedHolders, Invoke-ScopedRun, Invoke-ScopedStop and New-ScopeRoot call the
# helpers with the pinned parameters when the helper has them, and with main's shape when it does not
# (Get-HolderProcesses with no -Root, Stop-OwnTree with [int[]] process IDs, a plain object with an Id for
# New-OwnRoot). They exist so that the same case runs against both helpers and, against the old one, fails
# by the assertion that names the fault (the decoy returned, a command line read from everywhere, the
# decoy ended), and not by a parameter-binding error that proves nothing.
#
# THE TAGS (the architect's ruling R17). Each case names, in its name, the plants it is meant to fail on,
# as (plant <id>-<name>) or (plants <id>-<name>, <id>-<name>), the form scripts\plant-verdict.ps1 reads. A
# plant is one fault, made by one exact edit to the head's keeper-common.ps1, and has one id. Every case
# that carries a plant's id MUST fail on that plant, and a case that a plant cannot reach MUST NOT carry
# its id; a case MAY fail on a plant whose id it does not carry (the plant's collateral, which the verdict
# counts as untagged). "[control]" cases carry no plant id: they hold for the old helper and the new one,
# and show that a root that should be ended IS ended, so that a "survives" case cannot pass because
# nothing is ever ended. H01 is "[harness]".
#
# THE PLANT TABLE. Each edit is made to keeper-common.ps1 alone, in a copy of the tree, and its text MUST
# be found there exactly once. "->" separates the text found from the text that replaces it.
#   a01-snap-cmdline       Get-ProcessSnapshot: "-Property ProcessId,ParentProcessId,CreationDate) } catch"
#                          -> "-Property ProcessId,ParentProcessId,CreationDate,CommandLine) } catch".
#                          K03, K04, K08, K09, C04, C05.
#   a02-snap-noprops       Get-ProcessSnapshot: "Win32_Process -Property ProcessId,ParentProcessId,CreationDate) }"
#                          -> "Win32_Process) }". K03, K04, K08, K09, C04, C05.
#   a03-stop-snap-noprops  Stop-OwnTree alone: its "(Get-ProcessSnapshot)" -> "@(Get-CimInstance -ClassName
#                          Win32_Process)". C04, C05.
#   a04-cmdline-unfiltered Get-OwnCommandLine: "Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$id"
#                          -Property ProcessId,CreationDate,CommandLine)" -> "Get-CimInstance -ClassName
#                          Win32_Process -Property ProcessId,CreationDate,CommandLine | Where-Object
#                          { [int]$_.ProcessId -eq $id })". K03, K04, K05, C04, C05. K08 and K09 MUST NOT
#                          carry it: Get-RunProcesses never calls Get-OwnCommandLine.
#   a05-cmdline-execpath   Get-OwnCommandLine: "-Property ProcessId,CreationDate,CommandLine)" ->
#                          "-Property ProcessId,CreationDate,CommandLine,ExecutablePath)". K05.
#   a06-holder-from-pid    Get-HolderProcesses: "Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-HolderProcesses'"
#                          -> "Get-OwnTree @([Diagnostics.Process]::GetCurrentProcess()) (Get-ProcessSnapshot)
#                          'Get-HolderProcesses'". K01, K02, K04, K11.
#   a07-run-from-pid       Get-RunProcesses: "@(Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-RunProcesses')" ->
#                          "@(Get-OwnTree @([Diagnostics.Process]::GetCurrentProcess()) (Get-ProcessSnapshot)
#                          'Get-RunProcesses')". K07, K12. K09 MUST NOT carry it: the walk reads no command line.
#   a08-holder-process-roots-only  Get-HolderProcesses: a line "$Root = @($Root | Where-Object { $_ -is
#                          [Diagnostics.Process] })" before its "@(foreach ($e in @(Get-OwnTree ...". K02.
#   a09-barepid-accepted   Stop-OwnTree: before "foreach ($r in @($Roots)) { $null = Get-RootIdentity $r
#                          'Stop-OwnTree' }", a line that turns an int, or a string of digits, into
#                          [Diagnostics.Process]::GetProcessById. B01, B02, B03, B04, M01, M02, M03.
#   a10-barepid-string-accepted  As a09, for a string of digits only. B03, B04.
#   a11-refusal-text       Get-RootIdentity: "refuses a PID alone: a root is a Process" -> "refuses a bare
#                          PID: a root is a Process". B01, B03, M01.
#   a12-no-start-compare   Get-OwnTree: the line "if ([Math]::Abs(($created - $r.StartTime).TotalMilliseconds)
#                          -ge 1) { continue }" removed. K11, K12, B05, B06, B07.
#   a13-mismatch-walked    Get-OwnTree: that line's "{ continue }" -> "{ $walk.Add([pscustomobject]@{ Id =
#                          $r.Id; Created = $r.StartTime }); continue }". K11, K12, B05, B06, B07.
#   a14-tolerance-5000     Get-OwnTree: that line's "-ge 1)" -> "-ge 5000)". B07.
#   a15-no-abs             Get-OwnTree: that line's "[Math]::Abs(($created - $r.StartTime).TotalMilliseconds)"
#                          -> "(($created - $r.StartTime).TotalMilliseconds)". B07.
#   a16-sparing-never      Get-OwnTree: "if ($SparingHolders -and (Test-HolderLine (Get-OwnCommandLine $c)))"
#                          -> "if ($SparingHolders -and $false)". C02, C05, D02.
#   a17-no-walk-time       Get-OwnTree: the line "if ($created -lt $up.Created) { continue }" removed. K06,
#                          K10, C06.
#   a18-stop-kills-pid-children  Stop-OwnTree: before its "$tree = @(Get-OwnTree ...", a line that kills every
#                          process of the snapshot whose parent is $PID. B05, B07, C03.
#   a19-stopwatch-id       Stop-Watch: "Stop-OwnTree -Roots $Process }" -> "Stop-OwnTree -Roots $Process.Id }". D01.
#   a20-keeperonly-id      Stop-KeeperOnly: "Stop-OwnTree -Roots $Process -SparingHolders" -> "Stop-OwnTree
#                          -Roots $Process.Id -SparingHolders". D02.
#   a21-waitwatch-id       Wait-Watch: "Stop-OwnTree -Roots $Process; return -999" -> "Stop-OwnTree -Roots
#                          $Process.Id; return -999". D03.
#   b01-mismatch-get-only-stop  Get-OwnTree: "if ([Math]::Abs(" on the root's line -> "if ($Caller -like
#                          'Stop-*' -and [Math]::Abs(". K11, K12.
#   b02-barepid-mixed      Stop-OwnTree: "foreach ($r in @($Roots)) { $null = Get-RootIdentity ..." prefixed by
#                          "if (@($Roots).Count -gt 1) { $Roots = @($Roots | ForEach-Object { if ($_ -is [int])
#                          { [Diagnostics.Process]::GetProcessById($_) } else { $_ } }) }; ". M01, M02, M03.
#   b03-start-kind         New-OwnRoot: "if ($StartTime.Kind -eq [DateTimeKind]::Unspecified)" -> "if
#                          ($StartTime.Kind -ne [DateTimeKind]::Utc)". B10 (the zone MUST NOT be UTC).
#   d01-runprocs-barepid   Stop-RunProcesses: "if ($roots.Count -gt 0) { Stop-OwnTree -Roots $roots }" -> "if
#                          ($roots.Count -gt 0) { foreach ($rt in $roots) { try { Stop-OwnTree -Roots
#                          @([Diagnostics.Process]::GetProcessById([int]$rt.Id)) } catch { } } }", each root
#                          ended by its PID alone, its creation time ignored (R13). D04.
# C01 is a control: no plant in the table reaches it (a16 spares nothing, so the root is still ended).
#
# What it touches: a throwaway folder under $env:TEMP (conformance/keeper/keeper-common.ps1's
# Initialize-KeeperRun), the harness's child environment for it on every process, the run's copy of the
# ssh stub and a wrapper .cmd written beside it, and only the processes this run started, each held by
# its Process object (a handle pins the PID) and ended through it in a finally, whatever a helper did. The
# real %USERPROFILE%\.agentspace, ~/.ssh, the CA and %LOCALAPPDATA%\localswim-v2 are never read, written,
# listed or hashed, and nothing prints a command line or a path.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, then one summary line; exit 0 when every check
# passed, 1 when any failed.
# Run:  pwsh -NoProfile -File conformance\keeper\test-keeper-helpers-scope.ps1 [-Case <wildcard on a case's ID>]
param([string]$Case = '*')
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED conformance.md#the-harness: The keeper helpers are for Windows; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

# The real cmdlet, found before any function of this name exists and before the case's environment is set.
$script:cimReal = Get-Command -Name Get-CimInstance -CommandType Cmdlet

. (Join-Path $PSScriptRoot 'keeper-common.ps1')
Initialize-KeeperRun

# ---- The recording stand-in for Get-CimInstance ----

$script:cimCalls = [System.Collections.Generic.List[object]]::new()
$script:cimRecording = $false
$script:cimInject = $null

# Forwards to the real cmdlet. While recording, it records each call's class, filter and property list, and
# it passes an unfiltered snapshot through $script:cimInject when a case set one.
function Get-CimInstance {
  [CmdletBinding()]
  param([string]$ClassName, [string]$Filter, [string[]]$Property, [string]$Query, [string]$Namespace)
  if ($script:cimRecording) {
    $script:cimCalls.Add([pscustomobject]@{
        ClassName   = $ClassName
        HasFilter   = $PSBoundParameters.ContainsKey('Filter')
        Filter      = $Filter
        HasProperty = $PSBoundParameters.ContainsKey('Property')
        Property    = @($Property)
        Other       = (@($PSBoundParameters.Keys | Where-Object { $_ -notin 'ClassName', 'Filter', 'Property', 'ErrorAction' }) -join ',')
      })
  }
  $result = & $script:cimReal @PSBoundParameters
  if ($script:cimRecording -and $null -ne $script:cimInject -and -not $PSBoundParameters.ContainsKey('Filter')) { $result = @(& $script:cimInject @($result)) }
  $result
}

# Runs the body with recording on and returns what it produced, the message of the error it raised (or
# $null) and the calls it made.
function Invoke-Recorded([scriptblock]$Body, $Inject = $null) {
  $script:cimCalls.Clear()
  $script:cimInject = $Inject
  $script:cimRecording = $true
  $out = @()
  $err = $null
  try { $out = @(& $Body) } catch { $err = [string]$_.Exception.Message } finally { $script:cimRecording = $false; $script:cimInject = $null }
  [pscustomobject]@{ Output = $out; Error = $err; Calls = @($script:cimCalls.ToArray()) }
}

# ---- The adapter: the pinned parameters when the helper has them, main's shape when it has not ----

function Test-HasParameter([string]$Function, [string]$Name) {
  $c = Get-Command -Name $Function -CommandType Function -ErrorAction SilentlyContinue
  [bool]($c -and $c.Parameters.ContainsKey($Name))
}

function Invoke-ScopedHolders($Root) {
  if (Test-HasParameter 'Get-HolderProcesses' 'Root') { Get-HolderProcesses -Root $Root } else { Get-HolderProcesses }
}

function Invoke-ScopedRun($Root) {
  if (Test-HasParameter 'Get-RunProcesses' 'Root') { Get-RunProcesses -Root $Root } else { Get-RunProcesses }
}

function New-ScopeRoot([int]$ProcessId, [datetime]$StartTime) {
  if (Get-Command -Name New-OwnRoot -CommandType Function -ErrorAction SilentlyContinue) { New-OwnRoot -Id $ProcessId -StartTime $StartTime }
  else { [pscustomobject]@{ Id = $ProcessId; StartTime = $StartTime } }
}

# $Roots is an array of Process objects, New-OwnRoot objects, ints or strings of digits.
function Invoke-ScopedStop($Roots, [switch]$SparingHolders) {
  if (Test-HasParameter 'Stop-OwnTree' 'Roots') {
    if ($SparingHolders) { Stop-OwnTree -Roots $Roots -SparingHolders } else { Stop-OwnTree -Roots $Roots }
  } else {
    $ids = @($Roots | ForEach-Object { if ($null -ne $_.PSObject.Properties['Id']) { [int]$_.Id } else { [int]$_ } })
    if ($SparingHolders) { Stop-OwnTree $ids -SparingHolders } else { Stop-OwnTree $ids }
  }
}

# ---- Processes ----

# Every Process object a case holds. Each has its handle taken, which pins its PID.
$script:tracked = [System.Collections.Generic.List[object]]::new()

function Open-ScopeProcess([int]$ProcessId) {
  $p = [Diagnostics.Process]::GetProcessById($ProcessId)
  $null = $p.Handle
  $script:tracked.Add($p)
  $p
}

# Children of a process, read with the real cmdlet, so that the case's own reads are never recorded.
function Get-ScopeKids([int]$ParentId) {
  @(& $script:cimReal -ClassName Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue)
}

function Get-ScopeCommandLine([int]$ProcessId) {
  $c = & $script:cimReal -ClassName Win32_Process -Filter "ProcessId=$ProcessId" -ErrorAction SilentlyContinue
  if ($c) { [string]$c.CommandLine } else { '' }
}

# The child of a process that has the image name, as a Process object, or throws when none appears.
function Wait-ScopeKid($Parent, [string]$Name) {
  $script:scopeKid = $null
  $null = Wait-Until {
    $k = @(Get-ScopeKids $Parent.Id | Where-Object { $_.Name -ieq $Name })
    if ($k.Count -gt 0) { $script:scopeKid = $k[0]; $true } else { $false }
  } 30 $Parent
  if ($null -eq $script:scopeKid) { throw "No $Name child of a process this case started appeared." }
  Open-ScopeProcess ([int]$script:scopeKid.ProcessId)
}

# A holder-shaped process the case starts itself: the run's stub with the holder's arguments.
function Start-ScopeStub([string]$Alias) {
  $p = Start-Process -FilePath $stub -ArgumentList @('-N', '-o', 'ExitOnForwardFailure=yes', $Alias) -PassThru -WindowStyle Hidden
  $null = $p.Handle
  $script:tracked.Add($p)
  $p
}

function New-Tag { [guid]::NewGuid().ToString('N').Substring(0, 8) }

# A decoy and the ping it runs.
function New-DecoyFixture {
  $decoy = Start-ScopeStub ('scope-decoy-' + (New-Tag))
  $ping = Wait-ScopeKid $decoy 'PING.EXE'
  if (-not (Test-HolderLine (Get-ScopeCommandLine $decoy.Id))) { throw 'The decoy is not holder-shaped, so the check cannot show it ignored.' }
  [pscustomobject]@{ Decoy = $decoy; DecoyPing = $ping; Root = $null; Inner = $null; InnerPing = $null; TreeIds = @() }
}

# A decoy, started first so that it is older than the root, then a root whose command line is no holder's
# and whose one child is: a wrapper .cmd that runs the stub in a cmd.exe of its own, which runs the ping.
function New-TreeFixture {
  $f = New-DecoyFixture
  $tag = New-Tag
  $wrapper = Join-Path $temp "scope-root-$tag.cmd"
  $body = ('@echo off', "cmd /d /c `"`"$stub`" -N -o ExitOnForwardFailure=yes scope-holder-$tag`"") -join "`r`n"
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $wrapper), $body + "`r`n")
  $root = Start-Process -FilePath $wrapper -PassThru -WindowStyle Hidden
  $null = $root.Handle
  $script:tracked.Add($root)
  $inner = Wait-ScopeKid $root 'cmd.exe'
  $innerPing = Wait-ScopeKid $inner 'PING.EXE'
  if (Test-HolderLine (Get-ScopeCommandLine $root.Id)) { throw 'The root is holder-shaped, so the check cannot tell it from its child.' }
  if (-not (Test-HolderLine (Get-ScopeCommandLine $inner.Id))) { throw 'The root''s child is not holder-shaped.' }
  $f.Root = $root; $f.Inner = $inner; $f.InnerPing = $innerPing
  $f.TreeIds = @(Get-ScopeTreeIds $root)
  $f
}

# The root and everything below it, by parent PID, read with the real cmdlet.
function Get-ScopeTreeIds($Root) {
  $all = @(& $script:cimReal -ClassName Win32_Process -ErrorAction SilentlyContinue)
  $ids = [System.Collections.Generic.List[int]]::new()
  $ids.Add([int]$Root.Id)
  for ($i = 0; $i -lt $ids.Count; $i++) {
    foreach ($c in $all) { if ([int]$c.ParentProcessId -eq $ids[$i] -and -not $ids.Contains([int]$c.ProcessId)) { $ids.Add([int]$c.ProcessId) } }
  }
  @($ids)
}

# A rewrite of an unfiltered snapshot: the decoy, with its real creation time, reported as a child of the
# root. It is older than the root, which is a reused PID's signature, so a walk that checks creation time
# leaves it out.
function New-InjectBlock([int]$DecoyId, [int]$RootId) {
  {
    param($records)
    foreach ($r in @($records)) {
      if ([int]$r.ProcessId -eq $DecoyId) {
        $o = [ordered]@{}
        foreach ($property in $r.CimInstanceProperties) { $o[$property.Name] = $property.Value }
        $o['ParentProcessId'] = [uint32]$RootId
        [pscustomobject]$o
      } else { $r }
    }
  }.GetNewClosure()
}

# Ends every process the case holds, through its object, whatever a helper did. Leaves go first.
function Stop-Tracked {
  for ($i = $script:tracked.Count - 1; $i -ge 0; $i--) {
    $p = $script:tracked[$i]
    try { if (-not $p.HasExited) { $p.Kill() } } catch { }
  }
  foreach ($p in @($script:tracked)) { try { $null = $p.WaitForExit(10000) } catch { } }
}

# A process that was ended by a helper may still read as running for a moment: wait before reading a
# survivor, and wait on the exit of one that must be gone.
function Wait-Settled { Start-Sleep -Milliseconds 800 }
function Test-Survived($Process) { -not $Process.HasExited }
function Test-Ended($Process) { $Process.WaitForExit(10000) }

# ---- Reading the recorded calls ----

function Get-PropertyNames($Call) {
  @($Call.Property | ForEach-Object { [string]$_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}

function Test-SameSet($A, $B) {
  $x = @($A | ForEach-Object { ([string]$_).ToLowerInvariant() } | Sort-Object -Unique)
  $y = @($B | ForEach-Object { ([string]$_).ToLowerInvariant() } | Sort-Object -Unique)
  ($x -join ',') -ceq ($y -join ',')
}

# True when the call reads command lines: it names CommandLine or ExecutablePath or *, or names no
# property at all, which reads every one.
function Test-AsksCommandLine($Call) {
  if (-not $Call.HasProperty) { return $true }
  $names = @(Get-PropertyNames $Call | ForEach-Object { $_.ToLowerInvariant() })
  [bool]($names -contains 'commandline' -or $names -contains 'executablepath' -or $names -contains '*')
}

# The PID of a "ProcessId=<n>" filter, or $null for any other filter or none.
function Get-FilterPid($Call) {
  if ($Call.HasFilter -and $Call.Filter -match '\A\s*ProcessId\s*=\s*(\d+)\s*\z') { [int]$Matches[1] } else { $null }
}

function Get-ResultPid($Item) {
  if ($null -ne $Item.PSObject.Properties['ProcessId']) { [int]$Item.ProcessId }
  elseif ($null -ne $Item.PSObject.Properties['Id']) { [int]$Item.Id }
  else { [int]$Item }
}

function Get-ResultPids($Recorded) { @($Recorded.Output | ForEach-Object { Get-ResultPid $_ } | Sort-Object -Unique) }

# ---- Cases ----

function Test-Selected([string]$Id) { $Id -like $Case -or $Id -like "$Case[a-z]" }

function New-Verdict([bool]$Ok, [string]$Why = '') { [pscustomobject]@{ Ok = $Ok; Why = $Why } }

function Format-Text([string]$Text, [int]$Max = 120) {
  $m = ConvertTo-ConformanceMasked $Text
  if ($m.Length -gt $Max) { $m.Substring(0, $Max) } else { $m }
}

# $Plants is 'control', or the ids of the plants the case is meant to fail on, as <id>-<name>.
function Invoke-ScopeCase([string]$Id, [string[]]$Plants, [string]$Title, [scriptblock]$Body) {
  if (-not (Test-Selected $Id)) { return }
  $tag = if (@($Plants).Count -eq 1 -and $Plants[0] -ceq 'control') { '[control]' }
  elseif (@($Plants).Count -eq 1) { "(plant $($Plants[0]))" }
  else { "(plants $(@($Plants) -join ', '))" }
  $name = "conformance.md#the-harness: $Id $Title $tag"
  $v = $null
  try { $v = @(& $Body) | Select-Object -Last 1 } catch { $v = New-Verdict $false ('The case raised an error: ' + (Format-Text $_.Exception.Message)) }
  if ($null -eq $v -or $v -isnot [pscustomobject] -or $null -eq $v.PSObject.Properties['Ok']) { $v = New-Verdict $false 'The case returned no verdict.' }
  if ($v.Ok) { Write-ConformanceResult -Name $name -Status PASS }
  else { Write-ConformanceResult -Name $name -Status FAIL -Reason $v.Why }
}

# A fixture that could not be made fails every case that needs it, by its reason.
function Get-FixtureVerdict($Fixture) { if ($Fixture.Error) { New-Verdict $false ('The fixture was not made: ' + $Fixture.Error) } }

function New-FixtureOrError([scriptblock]$Make) {
  try { $f = & $Make; $f | Add-Member -NotePropertyName Error -NotePropertyValue $null -Force; $f }
  catch { [pscustomobject]@{ Error = (Format-Text $_.Exception.Message) } }
}

function Format-Pids($Pids) { if (@($Pids).Count -eq 0) { 'none' } else { (@($Pids) -join ', ') } }

# Shared checks over one recorded call.
function Test-SnapshotProps($Rec) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $snap = @($Rec.Calls | Where-Object { -not $_.HasFilter })
  $bad = @($snap | Where-Object { -not $_.HasProperty -or -not (Test-SameSet (Get-PropertyNames $_) @('ProcessId', 'ParentProcessId', 'CreationDate')) })
  New-Verdict ($snap.Count -ge 1 -and $bad.Count -eq 0) "Snapshot calls without a filter: $($snap.Count); of them, asking for any other properties or for no list: $($bad.Count)."
}
function Test-CommandLineReads($Rec, $Fixture) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $askers = @($Rec.Calls | Where-Object { Test-AsksCommandLine $_ })
  $pids = @($askers | ForEach-Object { Get-FilterPid $_ })
  $unfiltered = @($askers | Where-Object { $null -eq (Get-FilterPid $_) }).Count
  $outside = @($pids | Where-Object { $null -ne $_ -and $Fixture.TreeIds -notcontains $_ }).Count
  $decoyNamed = @($pids | Where-Object { $_ -eq $Fixture.Decoy.Id }).Count
  New-Verdict ($askers.Count -ge 1 -and $unfiltered -eq 0 -and $outside -eq 0 -and $pids -contains $Fixture.Inner.Id) "Calls that read command lines: $($askers.Count); with no single PID in the filter: $unfiltered; for a PID outside the root's tree: $outside; naming the decoy: $decoyNamed; one for the root's holder: $($pids -contains $Fixture.Inner.Id)."
}
# For a finder that needs no command line (Get-RunProcesses): it MAY read none, and a read it makes MUST be
# by the PID of one process in the root's tree.
function Test-CommandLineReadsAtMostTree($Rec, $Fixture) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $askers = @($Rec.Calls | Where-Object { Test-AsksCommandLine $_ })
  $pids = @($askers | ForEach-Object { Get-FilterPid $_ })
  $unfiltered = @($askers | Where-Object { $null -eq (Get-FilterPid $_) }).Count
  $outside = @($pids | Where-Object { $null -ne $_ -and $Fixture.TreeIds -notcontains $_ }).Count
  New-Verdict ($unfiltered -eq 0 -and $outside -eq 0) "Calls that read command lines: $($askers.Count); with no single PID in the filter: $unfiltered; for a PID outside the root's tree: $outside."
}
function Test-CommandLineProps($Rec) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $filtered = @($Rec.Calls | Where-Object { $_.HasFilter })
  $bad = @($filtered | Where-Object { -not $_.HasProperty -or -not (Test-SameSet (Get-PropertyNames $_) @('ProcessId', 'CreationDate', 'CommandLine')) })
  New-Verdict ($filtered.Count -ge 1 -and $bad.Count -eq 0) "Filtered calls: $($filtered.Count); of them, asking for other properties or for no list: $($bad.Count)."
}


$leftBehind = -1
try {
  $null = New-CaseHome

  # ---- The finders: Get-HolderProcesses and Get-RunProcesses ----
  if ($Case -eq '*' -or $Case -like 'K*') {
    $fx = New-FixtureOrError { New-TreeFixture }
    $recH = $recHInject = $recR = $recRInject = $recHOwn = $recHStale = $recRStale = $null
    if (-not $fx.Error) {
      # A root for the tree's own PID whose creation time is an hour before the live one: a reused PID's signature.
      $staleRoot = New-ScopeRoot $fx.Root.Id $fx.Root.StartTime.ToUniversalTime().AddHours(-1)
      $recHStale = Invoke-Recorded { Invoke-ScopedHolders $staleRoot }
      $recRStale = Invoke-Recorded { Invoke-ScopedRun $staleRoot }
      $inject = New-InjectBlock $fx.Decoy.Id $fx.Root.Id
      $recH = Invoke-Recorded { Invoke-ScopedHolders $fx.Root }
      $ownRoot = New-ScopeRoot $fx.Root.Id $fx.Root.StartTime.ToUniversalTime()
      $recHOwn = Invoke-Recorded { Invoke-ScopedHolders $ownRoot }
      $recHInject = Invoke-Recorded { Invoke-ScopedHolders $fx.Root } $inject
      $recR = Invoke-Recorded { Invoke-ScopedRun $fx.Root }
      $recRInject = Invoke-Recorded { Invoke-ScopedRun $fx.Root } $inject
    }

    Invoke-ScopeCase 'K01' @('a06-holder-from-pid') 'Get-HolderProcesses with a root returns the root''s holder and nothing else' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recH.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recH.Error)) }
      $got = Get-ResultPids $recH
      New-Verdict (($got -join ',') -ceq "$($fx.Inner.Id)") "Expected only the root's holder, $($fx.Inner.Id). Returned: $(Format-Pids $got). The decoy, $($fx.Decoy.Id), returned: $($got -contains $fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K02' @('a06-holder-from-pid', 'a08-holder-process-roots-only') 'Get-HolderProcesses with a New-OwnRoot root returns the root''s holder and nothing else' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recHOwn.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recHOwn.Error)) }
      $got = Get-ResultPids $recHOwn
      New-Verdict (($got -join ',') -ceq "$($fx.Inner.Id)") "Expected only the root's holder, $($fx.Inner.Id). Returned: $(Format-Pids $got). The decoy, $($fx.Decoy.Id), returned: $($got -contains $fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K03' @('a01-snap-cmdline', 'a02-snap-noprops', 'a04-cmdline-unfiltered') 'Get-HolderProcesses reads a snapshot of exactly ProcessId, ParentProcessId and CreationDate' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-SnapshotProps $recH
    }
    Invoke-ScopeCase 'K04' @('a01-snap-cmdline', 'a02-snap-noprops', 'a04-cmdline-unfiltered', 'a06-holder-from-pid') 'Get-HolderProcesses reads a command line only by the PID of a process in the root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineReads $recH $fx
    }
    Invoke-ScopeCase 'K05' @('a04-cmdline-unfiltered', 'a05-cmdline-execpath') 'Get-HolderProcesses''s per-process read asks for exactly ProcessId, CreationDate and CommandLine' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineProps $recH
    }
    Invoke-ScopeCase 'K06' @('a17-no-walk-time') 'Get-HolderProcesses does not return a process created before the root whose parent PID is the root''s' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recHInject.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recHInject.Error)) }
      $got = Get-ResultPids $recHInject
      New-Verdict ($got -notcontains $fx.Decoy.Id) "The decoy, $($fx.Decoy.Id), older than the root and reported as its child, was returned. Returned: $(Format-Pids $got)."
    }
    Invoke-ScopeCase 'K07' @('a07-run-from-pid') 'Get-RunProcesses with a root returns the root''s holder and nothing outside its tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recR.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recR.Error)) }
      $got = Get-ResultPids $recR
      $outside = @($got | Where-Object { $fx.TreeIds -notcontains $_ })
      New-Verdict ($got -contains $fx.Inner.Id -and $outside.Count -eq 0) "Returned: $(Format-Pids $got). The root's holder, $($fx.Inner.Id), returned: $($got -contains $fx.Inner.Id). Outside the tree: $(Format-Pids $outside). The decoy is $($fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K08' @('a01-snap-cmdline', 'a02-snap-noprops') 'Get-RunProcesses reads a snapshot of exactly ProcessId, ParentProcessId and CreationDate' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-SnapshotProps $recR
    }
    Invoke-ScopeCase 'K09' @('a01-snap-cmdline', 'a02-snap-noprops') 'Get-RunProcesses reads no command line, or one only by the PID of a process in the root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineReadsAtMostTree $recR $fx
    }
    Invoke-ScopeCase 'K10' @('a17-no-walk-time') 'Get-RunProcesses does not return a process created before the root whose parent PID is the root''s' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recRInject.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recRInject.Error)) }
      $got = Get-ResultPids $recRInject
      New-Verdict ($got -notcontains $fx.Decoy.Id) "The decoy, $($fx.Decoy.Id), older than the root and reported as its child, was returned. Returned: $(Format-Pids $got)."
    }
    # A root whose creation time does not match the live one is not walked, so nothing is found below it (pin T02-S01-P1).
    # Against main's helper, which has no -Root, the adapter makes the same call with none, so these fail by what they return.
    Invoke-ScopeCase 'K11' @('a06-holder-from-pid', 'a12-no-start-compare', 'a13-mismatch-walked', 'b01-mismatch-get-only-stop') 'Get-HolderProcesses with a root whose creation time is an hour before the live one returns nothing' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recHStale.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recHStale.Error)) }
      $got = Get-ResultPids $recHStale
      New-Verdict ($got.Count -eq 0) "Expected nothing. Returned: $(Format-Pids $got). The root's holder is $($fx.Inner.Id); the decoy is $($fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K12' @('a07-run-from-pid', 'a12-no-start-compare', 'a13-mismatch-walked', 'b01-mismatch-get-only-stop') 'Get-RunProcesses with a root whose creation time is an hour before the live one returns nothing' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recRStale.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recRStale.Error)) }
      $got = Get-ResultPids $recRStale
      New-Verdict ($got.Count -eq 0) "Expected nothing. Returned: $(Format-Pids $got). The root is $($fx.Root.Id); its holder is $($fx.Inner.Id); the decoy is $($fx.Decoy.Id)."
    }
    Stop-Tracked
  }

  # ---- Stop-OwnTree: a PID alone ----
  if ($Case -eq '*' -or $Case -like 'B*') {
    # An int.
    $fx = New-FixtureOrError { New-DecoyFixture }
    $thrown = $null
    if (-not $fx.Error) {
      $thrown = try { $null = Invoke-ScopedStop @([int]$fx.Decoy.Id); [pscustomobject]@{ Threw = $false; Message = '' } } catch { [pscustomobject]@{ Threw = $true; Message = [string]$_.Exception.Message } }
      Wait-Settled
    }
    Invoke-ScopeCase 'B01' @('a09-barepid-accepted', 'a11-refusal-text') 'Stop-OwnTree refuses a bare PID, an int, with a message that starts "Stop-OwnTree refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($thrown.Threw -and $thrown.Message.StartsWith('Stop-OwnTree refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($thrown.Threw). Message starts: $(Format-Text $thrown.Message 60)"
    }
    Invoke-ScopeCase 'B02' @('a09-barepid-accepted') 'A bare int PID does not end the process it names' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The process named by its PID alone, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A string of digits.
    $fx = New-FixtureOrError { New-DecoyFixture }
    $thrown = $null
    if (-not $fx.Error) {
      $thrown = try { $null = Invoke-ScopedStop @([string]$fx.Decoy.Id); [pscustomobject]@{ Threw = $false; Message = '' } } catch { [pscustomobject]@{ Threw = $true; Message = [string]$_.Exception.Message } }
      Wait-Settled
    }
    Invoke-ScopeCase 'B03' @('a09-barepid-accepted', 'a10-barepid-string-accepted', 'a11-refusal-text') 'Stop-OwnTree refuses a bare PID, a string of digits, with a message that starts "Stop-OwnTree refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($thrown.Threw -and $thrown.Message.StartsWith('Stop-OwnTree refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($thrown.Threw). Message starts: $(Format-Text $thrown.Message 60)"
    }
    Invoke-ScopeCase 'B04' @('a09-barepid-accepted', 'a10-barepid-string-accepted') 'A bare string PID does not end the process it names' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The process named by its PID alone, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A root whose creation time is an hour before the live one: a reused PID.
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $stale = New-ScopeRoot $fx.Decoy.Id $fx.Decoy.StartTime.ToUniversalTime().AddHours(-1)
      $null = try { Invoke-ScopedStop @($stale) } catch { }
      Wait-Settled
    }
    Invoke-ScopeCase 'B05' @('a12-no-start-compare', 'a13-mismatch-walked', 'a18-stop-kills-pid-children') 'A root whose creation time is an hour before the live one is not ended' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Survived $fx.Decoy) "The process, $($fx.Decoy.Id), whose creation time did not match, was ended."
    }
    Invoke-ScopeCase 'B06' @('a12-no-start-compare', 'a13-mismatch-walked') 'A root whose creation time does not match is not walked: its child is not ended' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Survived $fx.DecoyPing) "The child, $($fx.DecoyPing.Id), of a root whose creation time did not match, was ended."
    }
    Stop-Tracked

    # A root whose creation time is 2 ms after the live one: the difference the pin makes a mismatch is 1 ms.
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $late = New-ScopeRoot $fx.Decoy.Id $fx.Decoy.StartTime.ToUniversalTime().AddMilliseconds(2)
      $null = try { Invoke-ScopedStop @($late) } catch { }
      Wait-Settled
    }
    Invoke-ScopeCase 'B07' @('a12-no-start-compare', 'a13-mismatch-walked', 'a14-tolerance-5000', 'a15-no-abs', 'a18-stop-kills-pid-children') 'A root whose creation time is 2 ms after the live one is not ended' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Survived $fx.Decoy) "The process, $($fx.Decoy.Id), whose creation time was 2 ms off, was ended."
    }
    Stop-Tracked

    # Controls: a root that should be ended is.
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $exact = New-ScopeRoot $fx.Decoy.Id $fx.Decoy.StartTime.ToUniversalTime()
      $null = try { Invoke-ScopedStop @($exact) } catch { }
      $null = Test-Ended $fx.Decoy
    }
    Invoke-ScopeCase 'B08' 'control' 'A New-OwnRoot root with the live creation time is ended with its child' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)) "The process, $($fx.Decoy.Id), ended: $($fx.Decoy.HasExited). Its child ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $null = try { Invoke-ScopedStop @($fx.Decoy) } catch { }
      $null = Test-Ended $fx.Decoy
    }
    Invoke-ScopeCase 'B09' 'control' 'A Process object the case started is ended with its child' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)) "The process, $($fx.Decoy.Id), ended: $($fx.Decoy.HasExited). Its child ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A StartTime of Kind Local. The helper ACCEPTS it: New-OwnRoot reads Unspecified as UTC and converts any
    # other kind with ToUniversalTime(), so a Local time and the same instant in UTC are the same root, and the
    # one outcome asserted is that the decoy it names is ended. The laptop's zone MUST NOT be UTC, or the two
    # kinds could not be told apart and the case could not fail for a Local time read as UTC.
    $fx = New-FixtureOrError {
      $f = New-DecoyFixture
      $local = [DateTime]::SpecifyKind($f.Decoy.StartTime, [DateTimeKind]::Local)
      if ($local.Kind -ne [DateTimeKind]::Local) { throw 'The start time is not of Kind Local.' }
      if ([TimeZoneInfo]::Local.GetUtcOffset($local) -eq [TimeSpan]::Zero) { throw 'The laptop''s zone is UTC at the process''s start, so a Local time cannot be told from a UTC one.' }
      $f | Add-Member -NotePropertyName LocalStart -NotePropertyValue $local -Force
      $f
    }
    if (-not $fx.Error) {
      $localRoot = New-ScopeRoot $fx.Decoy.Id $fx.LocalStart
      $null = try { Invoke-ScopedStop @($localRoot) } catch { }
      $null = Test-Ended $fx.Decoy
    }
    Invoke-ScopeCase 'B10' @('b03-start-kind') 'A New-OwnRoot root whose StartTime is of Kind Local, the live creation time, ends the process' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Ended $fx.Decoy) "The process, $($fx.Decoy.Id), whose creation time was given as a Local time and is the live one, was not ended."
    }
    Stop-Tracked
  }

  # ---- Stop-OwnTree: roots are checked before anything is ended ----
  if ($Case -eq '*' -or $Case -like 'M*') {
    # A valid root first, then a decoy's bare int PID: the whole call is refused, and nothing is ended.
    $fx = New-FixtureOrError { New-TreeFixture }
    $thrown = $null
    if (-not $fx.Error) {
      $thrown = try { $null = Invoke-ScopedStop @($fx.Root, [int]$fx.Decoy.Id); [pscustomobject]@{ Threw = $false; Message = '' } } catch { [pscustomobject]@{ Threw = $true; Message = [string]$_.Exception.Message } }
      Wait-Settled
    }
    Invoke-ScopeCase 'M01' @('a09-barepid-accepted', 'a11-refusal-text', 'b02-barepid-mixed') 'Stop-OwnTree given a valid root and a bare int PID refuses, with a message that starts "Stop-OwnTree refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($thrown.Threw -and $thrown.Message.StartsWith('Stop-OwnTree refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($thrown.Threw). Message starts: $(Format-Text $thrown.Message 60)"
    }
    Invoke-ScopeCase 'M02' @('a09-barepid-accepted', 'b02-barepid-mixed') 'Stop-OwnTree given a valid root and a bare int PID ends nothing of the valid root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Root) -and (Test-Survived $fx.Inner) -and (Test-Survived $fx.InnerPing)) "The valid root, $($fx.Root.Id), was ended: $($fx.Root.HasExited). Its holder was ended: $($fx.Inner.HasExited). The process below the holder was ended: $($fx.InnerPing.HasExited)."
    }
    Invoke-ScopeCase 'M03' @('a09-barepid-accepted', 'b02-barepid-mixed') 'Stop-OwnTree given a valid root and a bare int PID does not end the process the PID names' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The process named by its PID alone, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked
  }

  # ---- Stop-OwnTree: what it ends, what it spares, what it reads ----
  if ($Case -eq '*' -or $Case -like 'C*') {
    $fx = New-FixtureOrError { New-TreeFixture }
    $recS = $null
    if (-not $fx.Error) {
      $recS = Invoke-Recorded { Invoke-ScopedStop @($fx.Root) -SparingHolders }
      $null = Test-Ended $fx.Root
      Wait-Settled
    }
    Invoke-ScopeCase 'C01' 'control' 'Stop-OwnTree -SparingHolders ends the root' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Ended $fx.Root) "The root, $($fx.Root.Id), was not ended. The call's error: $(Format-Text $recS.Error)"
    }
    Invoke-ScopeCase 'C02' @('a16-sparing-never') 'Stop-OwnTree -SparingHolders leaves the holder, and the process below it, running' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Inner) -and (Test-Survived $fx.InnerPing)) "The holder, $($fx.Inner.Id), was ended: $($fx.Inner.HasExited). The process below it was ended: $($fx.InnerPing.HasExited)."
    }
    Invoke-ScopeCase 'C03' @('a18-stop-kills-pid-children') 'Stop-OwnTree leaves a holder-shaped process outside the root''s tree running' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The decoy, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Invoke-ScopeCase 'C04' @('a01-snap-cmdline', 'a02-snap-noprops', 'a03-stop-snap-noprops', 'a04-cmdline-unfiltered') 'Stop-OwnTree reads a snapshot of exactly ProcessId, ParentProcessId and CreationDate' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-SnapshotProps $recS
    }
    Invoke-ScopeCase 'C05' @('a01-snap-cmdline', 'a02-snap-noprops', 'a03-stop-snap-noprops', 'a04-cmdline-unfiltered', 'a16-sparing-never') 'Stop-OwnTree -SparingHolders reads a command line only by the PID of a process in the root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineReads $recS $fx
    }
    Stop-Tracked

    # The walk's creation-time check, in Stop-OwnTree: the decoy is older than the root and reported as its child.
    $fx = New-FixtureOrError { New-TreeFixture }
    if (-not $fx.Error) {
      $inject = New-InjectBlock $fx.Decoy.Id $fx.Root.Id
      $recW = Invoke-Recorded { Invoke-ScopedStop @($fx.Root) } $inject
      $null = Test-Ended $fx.Root
      Wait-Settled
    }
    Invoke-ScopeCase 'C06' @('a17-no-walk-time') 'Stop-OwnTree ends the root''s tree and not a process created before the root whose parent PID is the root''s' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $treeEnded = (Test-Ended $fx.Root) -and (Test-Ended $fx.Inner) -and (Test-Ended $fx.InnerPing)
      New-Verdict ($treeEnded -and (Test-Survived $fx.Decoy)) "The root's tree ended: $treeEnded. The decoy, $($fx.Decoy.Id), older than the root and reported as its child, ended: $($fx.Decoy.HasExited). The call's error: $(Format-Text $recW.Error)"
    }
    Stop-Tracked
  }

  # ---- The callers that held a bare PID: Stop-Watch, Stop-KeeperOnly, Wait-Watch and Stop-RunProcesses ----
  if ($Case -eq '*' -or $Case -like 'D*') {
    $fx = New-FixtureOrError { New-TreeFixture }
    if (-not $fx.Error) { $null = try { Stop-Watch $fx.Root } catch { }; $null = Test-Ended $fx.Root; Wait-Settled }
    Invoke-ScopeCase 'D01' @('a19-stopwatch-id') 'Stop-Watch ends the process it is given and everything below it' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Ended $fx.Root) -and (Test-Ended $fx.Inner) -and (Test-Ended $fx.InnerPing)) "The root ended: $($fx.Root.HasExited). Its holder ended: $($fx.Inner.HasExited). The process below it ended: $($fx.InnerPing.HasExited)."
    }
    Stop-Tracked

    $fx = New-FixtureOrError { New-TreeFixture }
    $killed = $null
    if (-not $fx.Error) { $killed = try { Stop-KeeperOnly $fx.Root } catch { $false }; $null = Test-Ended $fx.Root; Wait-Settled }
    Invoke-ScopeCase 'D02' @('a16-sparing-never', 'a20-keeperonly-id') 'Stop-KeeperOnly ends the keeper it is given, spares its holder and says so' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($killed -eq $true -and (Test-Ended $fx.Root) -and (Test-Survived $fx.Inner) -and (Test-Survived $fx.InnerPing)) "It answered: $killed. The root ended: $($fx.Root.HasExited). Its holder ended: $($fx.Inner.HasExited). The process below the holder ended: $($fx.InnerPing.HasExited)."
    }
    Stop-Tracked

    $fx = New-FixtureOrError { New-TreeFixture }
    $code = $null
    if (-not $fx.Error) { $code = try { Wait-Watch $fx.Root 1 } catch { 'raised' }; $null = Test-Ended $fx.Root; Wait-Settled }
    Invoke-ScopeCase 'D03' @('a21-waitwatch-id') 'Wait-Watch ends a process that does not end in time with its tree, and answers -999' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ("$code" -ceq '-999' -and (Test-Ended $fx.Root) -and (Test-Ended $fx.Inner) -and (Test-Ended $fx.InnerPing)) "It answered: $code. The root ended: $($fx.Root.HasExited). Its holder ended: $($fx.Inner.HasExited). The process below it ended: $($fx.InnerPing.HasExited)."
    }
    Stop-Tracked

    # The run's cleanup ends its roots as roots (R13, R17): a registered root whose creation time is an hour
    # before the live one is a reused PID's signature, and Stop-RunProcesses MUST NOT end the process that
    # now has the PID. The root is registered with New-OwnRoot and Register-OwnRoot as the run registers a
    # record's, and the fixture holds only once Get-RunRoots returns it. The decoy is ended through its
    # Process object by Stop-Tracked, whatever the helper did.
    $fx = New-FixtureOrError {
      $f = New-DecoyFixture
      $staleStart = $f.Decoy.StartTime.ToUniversalTime().AddHours(-1)
      Register-OwnRoot (New-OwnRoot -Id $f.Decoy.Id -StartTime $staleStart)
      $held = @(Get-RunRoots | Where-Object { [int]$_.Id -eq $f.Decoy.Id -and $_.StartTime.Ticks -eq $staleStart.Ticks })
      if ($held.Count -ne 1) { throw "Get-RunRoots holds the registered root $($held.Count) time(s), not once." }
      $f
    }
    $stopErr = $null
    if (-not $fx.Error) {
      $stopErr = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      Wait-Settled
    }
    Invoke-ScopeCase 'D04' @('d01-runprocs-barepid') 'Stop-RunProcesses leaves running a process whose PID a registered root names with a creation time an hour before the live one' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $stopErr -and (Test-Survived $fx.Decoy)) "The call's error: $(if ($null -eq $stopErr) { 'none' } else { Format-Text $stopErr }). The process, $($fx.Decoy.Id), whose creation time did not match its root's, was ended: $($fx.Decoy.HasExited)."
    }
    Stop-Tracked
  }
} finally {
  Stop-Tracked
  Restore-CaseEnvironment
  $leftBehind = @($script:tracked | Where-Object { -not $_.HasExited }).Count
  if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $temp) -Recurse -Force -ErrorAction SilentlyContinue }
}

if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'conformance.md#the-harness: H01 The run leaves no process it started behind [harness]' -Status PASS }
else { Write-ConformanceResult -Name 'conformance.md#the-harness: H01 The run leaves no process it started behind [harness]' -Status FAIL -Reason "$leftBehind process(es) this run started were still running after the cleanup." }
Exit-ConformanceRun
