#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md and docs/state.md document, with a stand-in for ssh (a program outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE KEEPER'S CASES FOR A HOLDER RECORD THAT CANNOT BE READ, PASS AFTER PASS
# (v1.2, E1.2-T01-S02, card #0347; D138's ruling K2, card #0340; docs/keeper.md, "Trusting the record", item 1).
# It checks behavior that main's keeper at 43ab3bb does not have, so it is expected to FAIL against that keeper
# (which, for a record that could not be read, goes on as with no holder: it logs lost for a tracked holder and
# then starts a second holder, and it never writes the failed line below), and a keeper that meets K2 MUST pass
# every line.
#
# The ruling (K2, as the architect ruled it, 2026-12-03):
#   R1  A holder record that could not be read (an I/O error other than not found, such as a sharing violation)
#       holds its host's turn: no start, no lost line, nothing stopped, nothing removed. The next pass reads it again.
#   R2  Passes 1 and 2 in a row that cannot read it write no failed line. With a ready lease or a tracked holder
#       the host's turn writes no line at all; with neither it writes today's idle line.
#   R3  From the third pass in a row, each such pass writes exactly one line, in place of the turn's other line:
#         <time> failed lease=- alias=- pid=- host=<host> reason=The holder record could not be read in <n> passes in a row: Windows error <code>.
#       n is 3, 4, ... and code is a number alone (32 for a sharing violation). The exit code stays 0.
#   R4  The count lives in memory, per host, in a watching keeper (-Watch). A one-pass run is a new process and
#       counts its one pass as the first, so it never writes the failed line. A turn that reads the record
#       (whole, valid or not) sets the host's count to 0.
#
# How the cases hold the record. The record is valid and names a running stand-in for a holder. The case opens it
# from its own process with FileMode.Open, FileAccess.Read and FileShare.None, which gives any other reader a
# sharing violation (Windows error 32) and a removal the same, and lets the keeper's own process do nothing to
# it. A watching case takes and gives the hold while it holds board-holder.lock, as test-unmet-hosts-watch.ps1's
# H11 does: no pass is under way when the hold changes, so the first pass after the lock is let go is the first
# pass of a count, or the first pass that reads the file. No pass is counted by a window of time.
#
# How the cases count passes. Every watching case also gives the box's host (swimcoach) a ready lease and a
# running holder whose record is never held, so that its turn writes one kept line in every pass, and always
# before the turn of agentspace's host (the registry's order). A pass is the lines from one swimcoach kept line to
# the next, so pass n of a stretch is read from the keeper's own log, never from a wall-clock window. A line that
# is a skipped line (a pass that found board-holder.lock held) is not part of any pass, and a pass that stopped
# before its hosts neither counts nor resets (keeper.md, "A record that could not be read").
#
# Cases:
#   K2a  A tracked holder (adopted in the keeper's first pass) and a ready lease. The record is held for 6 passes:
#        passes 1 and 2 write no line, passes 3 to 6 write the failed line with n = 3 to 6 and code 32, no pass
#        starts a holder or logs lost or stopped, the holder keeps running and the record is neither removed
#        nor changed. The hold is let go: the next pass reads the record and logs kept for the same holder.
#        It is held again for 6 passes and the count starts again: passes 1 and 2 write no line, pass 3 writes
#        n = 3 (not a number carried over from the first stretch).
#   K2b  The same record held from before the keeper starts, so the keeper never tracked the holder (a ready
#        lease, no tracked holder), -MaxPasses 5: no line for agentspace's host in passes 1 and 2, the failed line in
#        passes 3 to 5, no start, exit 0.
#   K2c  No lease for the host, a running holder named by the held record, -MaxPasses 5: today's idle line for
#        agentspace's host in passes 1 and 2, the failed line in place of it from pass 3, the holder not stopped, exit 0.
#   K2d  The same record held with a ready lease and three one-pass runs in a row (each a new process): each exits 0
#        and writes no line at all, so no run writes the failed line however many have run (the count is not on
#        disk); then the hold is let go and a fourth one-pass run reads the record and logs kept.
#
# Plants (each check names the plant it fails on, or says (no plant: <why>), in the form scripts\plant-verdict.ps1
# reads). A plant is one edit to `fn turn` of crates\agentspace-keeper\src\pass.rs, applied by the runner to a copy
# of the tree (a git archive extract outside every worktree), never to a worktree:
#   pl01-unreadable-starts   The arm of `turn` for a record that could not be read goes on as with no holder (main's behavior),
#                            so a ready lease with no tracked holder starts a second holder.
#   pl02-unreadable-lost     The same for a tracked holder only: lost is logged in the pass (an untracked holder is held as K2 asks).
#   pl03-failed-early        UNREAD_PASSES_TO_FAIL is 1, so the failed line is written in passes 1 and 2 as well.
#   pl04-never-failed        The condition that writes the failed line is never true.
#   pl05-count-not-reset     A turn that read the record leaves the host's count as it was (watch.rs), so the second stretch carries on.
#   pl06-count-on-disk       The count is kept between processes, so a one-pass run can write the failed line (not built into a plant
#                            of this run: no such code exists to edit).
#   pl07-held-record-removed The held record is removed or changed (not built into a plant of this run, for the same reason).
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the
# keeper's own arguments unchanged: <program> -SshExe <stub> -Now <time>, or <program> -Watch -SshExe <stub> .... Each
# runs with a throwaway USERPROFILE and state folder, a stub -SshExe, a stand-in guard (AGENTSPACE_GUARD_CMD) and
# tripwires for aws, ssh and scp (keeper-common.ps1's New-CaseHome names all four), and a hosts.json the case writes
# under the throwaway USERPROFILE. Nothing of Terry's real state is read or written. Every write and delete goes
# through Assert-ConformancePath at the call, and only processes this run started are stopped, each by a checked PID
# and creation time. Nothing a case prints holds a process's environment.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary
# line; exit 0 when every check passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-unmet-held-holder-record.ps1 [-Case <wildcard on a case's ID>]
param([string]$Case = '*')
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED keeper.md#where-it-runs: The keeper specified is a Windows keeper; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

. (Join-Path $PSScriptRoot 'keeper-common.ps1')
. (Join-Path $PSScriptRoot 'keeper-hosts-common.ps1')

# Resolved before the first case, which strips AGENTSPACE_* from the environment.
$keeperCmd = Resolve-KeeperProgram
if (-not $keeperCmd -or -not (Test-Path -LiteralPath $keeperCmd -PathType Leaf)) {
  Write-ConformanceResult -Name 'keeper.md#command-line: The program that AGENTSPACE_KEEPER_CMD names exists' -Status FAIL -Reason $(if ($keeperCmd) { "$(ConvertTo-ConformanceMasked $keeperCmd) is not a file." } else { 'Neither the variable nor its default names a program.' })
  Exit-ConformanceRun
}

# The run's folder is made inside this try, with everything after it down to the closing finally, so that the
# finally removes it whatever throws (D144 C10, #0391). The lines between are not indented, to keep the diff small.
try {
Initialize-KeeperRun
Initialize-HostsRun

function Test-Selected([string]$Id) { $Id -like $Case }

$plStarts = 'plant pl01-unreadable-starts'
$plLost = 'plant pl02-unreadable-lost'
$plEarly = 'plant pl03-failed-early'
$plNever = 'plant pl04-never-failed'
$plNotReset = 'plant pl05-count-not-reset'
$plOnDisk = 'plant pl06-count-on-disk'
$plRemoved = 'plant pl07-held-record-removed'

# The flags of the watching cases: an interval of 1 second, no backoff that matters, and a release grace of 1 second, so that a keeper
# that dropped a tracked holder would restart it within a pass or two.
$watchBase = @('-IntervalSeconds', '1', '-BackoffBaseSeconds', '1', '-BackoffMaxSeconds', '1', '-FastFailureSeconds', '600', '-ReleaseGraceSeconds', '1')

# ---- Lines ----

# The failed line of the third pass and after: exact, with n and the Windows error's number alone.
function Test-HrFailedLine([string]$Line, [int]$N, [int]$Code = 32) {
  $Line -cmatch ($logTime + 'failed lease=- alias=- pid=- host=' + [regex]::Escape($pProject) + ' reason=The holder record could not be read in ' + $N + ' passes in a row: Windows error ' + $Code + '\.\z')
}

function Test-HrBoxKeptLine([string]$Line) {
  $Line -cmatch ($logTime + 'kept lease=' + [regex]::Escape((Get-HostLeaseId 'b1')) + ' alias=' + [regex]::Escape((Get-HostAlias $boxProject 'b1')) + ' pid=\d+ host=' + [regex]::Escape($boxProject) + '\z')
}

function Test-HrSkippedLine([string]$Line) { $Line -cmatch ($logTime + 'skipped(\s|\z)') }

function Test-HrPKeptLine([string]$Line) { $Line -cmatch ($logTime + 'kept lease=' + [regex]::Escape((Get-HostLeaseId 'c1')) + ' alias=' + [regex]::Escape((Get-HostAlias $pProject 'c1')) + ' pid=\d+ host=' + [regex]::Escape($pProject) + '\z') }

function Get-HrLinesAfter([int]$Count) {
  $log = Read-LogLines
  if ($Count -lt $log.Count) { @($log[$Count..($log.Count - 1)]) } else { @() }
}

# Splits lines into passes by the box's kept lines: item 0 holds what comes before the first of them, item i
# holds the lines after the i-th one and before the next. A skipped line belongs to no pass.
function Split-HrPasses($Lines) {
  $passes = [System.Collections.Generic.List[object]]::new()
  $passes.Add([System.Collections.Generic.List[string]]::new())
  foreach ($l in $Lines) {
    if (Test-HrSkippedLine $l) { continue }
    if (Test-HrBoxKeptLine $l) { $passes.Add([System.Collections.Generic.List[string]]::new()); continue }
    $passes[$passes.Count - 1].Add($l)
  }
  , $passes
}

# The number of passes the lines show to have begun.
function Get-HrPassCount($Lines) { @($Lines | Where-Object { Test-HrBoxKeptLine $_ }).Count }

# ---- Holding the record ----

function Open-HrHold([string]$Path) {
  $box = @{ Stream = $null }
  $got = Wait-Until {
    try { $box.Stream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $runHome -Path $Path), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None); $true } catch [IO.IOException] { $false }
  } 30
  if ($got) { $box.Stream } else { $null }
}

function Read-HrHeldBytes([IO.FileStream]$Hold) {
  $Hold.Position = 0
  $ms = [IO.MemoryStream]::new()
  $Hold.CopyTo($ms)
  , $ms.ToArray()
}

function Test-HrSameBytes([byte[]]$A, [byte[]]$B) { [Linq.Enumerable]::SequenceEqual([byte[]]$A, [byte[]]$B) }

# The processes of this run whose command line names the host's alias: the stand-in holders.
function Get-HrAliasProcesses([string]$Alias) { @(Get-HolderProcesses | Where-Object { ([string]$_.CommandLine).Contains($Alias) }) }

# The lines of agentspace's host that show a start was tried, whether or not it ended: a started line, a hold-off line, and a
# failed line that names the lease (a start's failure; the failed line of K2 names none). A start whose record could not be
# written is stopped again and logs only its failed line, so a count of holders at the end of a stretch cannot show it.
function Get-HrStartAttemptLines($Lines) {
  @($Lines | Where-Object {
      $_ -cmatch ' host=agentspace(\s|\z)' -and ($_ -cmatch ($logTime + '(started|backoff|grace) ') -or $_ -cmatch ($logTime + 'failed lease=' + [regex]::Escape((Get-HostLeaseId 'c1')) + ' '))
    })
}

function Start-HrLaunchSampler { $s = [AgentspaceTestHosts.LaunchSampler]::new($env:AGENTSPACE_STATE_DIR); $s.Start(); $s }

# The registry of the box and <p>, a running stand-in holder on each host with its record, and the leases asked for.
# Returns the box's and <p>'s holders.
function Initialize-HrHosts([bool]$PLease, [bool]$PHolder = $true) {
  Write-Registry @((New-HostRecord $boxProject), (New-HostRecord $pProject))
  $leases = @(New-HostLease $boxProject 'b1' $farFuture)
  if ($PLease) { $leases += New-HostLease $pProject 'c1' $farFuture }
  Write-Leases $leases
  $b = Start-HostHolder $boxProject 'b1' -Forward
  $p = if ($PHolder) { Start-HostHolder $pProject 'c1' -Forward } else { $null }
  [pscustomobject]@{ Box = $b; P = $p }
}

# The checks of a stretch of held passes, read from the keeper's own log. $Passes is Split-HrPasses's answer for
# the lines of the stretch; passes 1 to $To are read, so the (To + 1)-th kept line of the box MUST have been seen
# for pass $To to be whole. $Quiet is 'none' (a host with a ready lease or a tracked holder) or 'idle'.
function Add-HrStretchChecks($Passes, [int]$To, [string]$Quiet, [string]$Label, [string]$EarlyTag, [string]$FailedTag) {
  $early = @()
  foreach ($i in 1..2) { $early += , @($Passes[$i]) }
  $quietOk = if ($Quiet -ceq 'none') {
    @($early | Where-Object { $_.Count -ne 0 }).Count -eq 0
  } else {
    @($early | Where-Object { $_.Count -eq 1 -and (Test-IdleLine $_[0] $pProject) }).Count -eq 2
  }
  $quietText = if ($Quiet -ceq 'none') { 'writes no line for agentspace''s host' } else { 'writes today''s idle line for agentspace''s host and nothing else' }
  Add-HostCheck $quietOk "$Label`: Passes 1 and 2 in a row each $quietText, and no failed line ($EarlyTag)" "Pass 1: $(@($Passes[1]) -join ' | '). Pass 2: $(@($Passes[2]) -join ' | ')"
  $third = @($Passes[3])
  Add-HostCheck ($third.Count -eq 1 -and (Test-HrFailedLine $third[0] 3)) "$Label`: Pass 3 in a row writes exactly one line, the failed line with n = 3 and Windows error 32 ($FailedTag)" "Pass 3: $($third -join ' | ')"
  $later = @()
  $laterOk = $To -ge 4
  foreach ($i in 4..$To) {
    $l = @($Passes[$i])
    if (-not ($l.Count -eq 1 -and (Test-HrFailedLine $l[0] $i))) { $laterOk = $false }
    $later += "Pass ${i}: $($l -join ' | ')"
  }
  Add-HostCheck $laterOk "$Label`: Each pass from the 4th to the ${To}th writes exactly one line, the failed line with n = its number in a row ($FailedTag)" ($later -join '. ')
}

  # K2a. A tracked holder and a ready lease; the record is held, let go, and held again.
  if (Test-Selected 'K2a') { Invoke-HostCase 'K2a' 'keeper.md#trusting-the-record' {
    $h = Initialize-HrHosts $true
    $recordPath = Get-HostRecordPath $pProject
    $before = [IO.File]::ReadAllBytes($recordPath)
    $alias = Get-HostAlias $pProject 'c1'
    $smp = Start-HrLaunchSampler
    $proc = Start-Watch (@('-MaxPasses', '200') + $watchBase) $stub
    $passLock = $null
    $hold = $null
    try {
      $adopted = Wait-Until { @((Read-LogLines) | Where-Object { Test-HrPKeptLine $_ }).Count -ge 1 } 60 $proc
      Add-HostCheck $adopted 'Before the hold: The keeper''s first pass keeps the holder it did not start, and tracks it' "Log: $((Read-LogLines) -join ' | ')"
      if (-not $adopted) { return }
      $aliasProcs = @(Get-HrAliasProcesses $alias).Count

      # First stretch: take the pass lock (no pass is under way), hold the record, let the pass lock go.
      $passLock = Lock-PassLock $proc
      if (-not $passLock) { Add-HostCheck $false 'The check takes board-holder.lock between two passes' 'It could not be taken in 30 seconds.'; return }
      $hold = Open-HrHold $recordPath
      if (-not $hold) { Add-HostCheck $false 'The check holds the record while no pass runs' 'It could not be held in 30 seconds.'; return }
      $mark = (Read-LogLines).Count
      $passLock.Dispose(); $passLock = $null
      $seen = Wait-Until { (Get-HrPassCount (Get-HrLinesAfter $mark)) -ge 7 } 90 $proc
      $lines = @(Get-HrLinesAfter $mark)
      Add-HostCheck $seen 'First stretch: The keeper makes 7 passes while the record is held' "Passes begun: $(Get-HrPassCount $lines)."
      if (-not $seen) { return }
      $passes = Split-HrPasses $lines
      Add-HrStretchChecks $passes 6 'none' 'First stretch, a tracked holder and a ready lease' $plEarly $plNever
      $tries = @(Get-HrStartAttemptLines $lines)
      Add-HostCheck ($tries.Count -eq 0 -and @($smp.Tokens).Count -eq 0 -and (Get-HrAliasProcesses $alias).Count -eq $aliasProcs) "First stretch: No pass tries to start a holder: no started, backoff, grace or start-failure line for agentspace, no launch file, and no new stand-in holder ($plStarts)" "Start lines: $($tries -join ' | '). Launch files seen: $(@($smp.Tokens).Count). Holders for agentspace: $((Get-HrAliasProcesses $alias).Count), before $aliasProcs."
      Add-HostCheck (@($lines | Where-Object { $_ -cmatch ($logTime + '(lost|stopped) ') }).Count -eq 0) "First stretch: No pass logs lost or stopped for a holder ($plLost)" "Lines: $(@($lines | Where-Object { $_ -cmatch ' (lost|stopped) ' }) -join ' | ')"
      Add-HostCheck ((Test-TreeAlive $h.P) -and (Test-TreeAlive $h.Box)) 'First stretch: Both stand-in holders are left running (no plant: the passes after a stop would show the stop as a stopped line or a start)' 'A stand-in was stopped.'
      $stillThere = (Test-Path -LiteralPath $recordPath -PathType Leaf) -and (Test-HrSameBytes $before (Read-HrHeldBytes $hold))
      Add-HostCheck $stillThere "First stretch: The record is not removed and its bytes are not changed ($plRemoved)" 'The file is gone or its bytes changed.'

      # Let the hold go while no pass runs: the next pass reads the record again and keeps the same holder.
      $passLock = Lock-PassLock $proc
      if (-not $passLock) { Add-HostCheck $false 'The check takes board-holder.lock between two passes, to let the hold go' 'It could not be taken in 30 seconds.'; return }
      $hold.Dispose(); $hold = $null
      $mark2 = (Read-LogLines).Count
      $passLock.Dispose(); $passLock = $null
      $read = Wait-Until { @((Get-HrLinesAfter $mark2) | Where-Object { Test-HrPKeptLine $_ }).Count -ge 1 } 60 $proc
      $after = @(Get-HrLinesAfter $mark2)
      $agentLines = @($after | Where-Object { $_ -cmatch ' host=agentspace(\s|\z)' })
      Add-HostCheck ($read -and $agentLines.Count -ge 1 -and (Test-HrPKeptLine $agentLines[0])) "The hold let go: The next pass reads the record and logs kept for the holder it names, not the failed line (no plant: a keeper that reads the record logs kept whether or not it ever wrote the failed line)" "Lines for agentspace: $($agentLines -join ' | ')"
      Add-HostCheck (@($after | Where-Object { $_ -cmatch ' failed ' -or $_ -cmatch ($logTime + '(started|lost|stopped) ') }).Count -eq 0 -and (Test-TreeAlive $h.P)) "The hold let go: No failed, started, lost or stopped line, and the holder runs (no plant: a keeper that reads the record again keeps the holder whatever it did while the record was held)" "Lines: $($after -join ' | ')"

      # Second stretch: held again, between two passes. The count starts from 0.
      $passLock = Lock-PassLock $proc
      if (-not $passLock) { Add-HostCheck $false 'The check takes board-holder.lock between two passes, to hold again' 'It could not be taken in 30 seconds.'; return }
      $hold = Open-HrHold $recordPath
      if (-not $hold) { Add-HostCheck $false 'The check holds the record again while no pass runs' 'It could not be held in 30 seconds.'; return }
      $mark3 = (Read-LogLines).Count
      $passLock.Dispose(); $passLock = $null
      $seen = Wait-Until { (Get-HrPassCount (Get-HrLinesAfter $mark3)) -ge 7 } 90 $proc
      $lines3 = @(Get-HrLinesAfter $mark3)
      Add-HostCheck $seen 'Second stretch: The keeper makes 7 passes while the record is held again' "Passes begun: $(Get-HrPassCount $lines3)."
      if (-not $seen) { return }
      $passes3 = Split-HrPasses $lines3
      Add-HrStretchChecks $passes3 6 'none' 'Second stretch, after a pass that read the record' $plNotReset $plNotReset
      $tries3 = @(Get-HrStartAttemptLines $lines3)
      Add-HostCheck ($tries3.Count -eq 0 -and @($smp.Tokens).Count -eq 0 -and @($lines3 | Where-Object { $_ -cmatch ($logTime + '(lost|stopped) ') }).Count -eq 0 -and (Test-TreeAlive $h.P)) "Second stretch: No pass tries to start a holder or logs lost or stopped, and the holder runs ($plStarts)" "Start lines: $($tries3 -join ' | '). Launch files seen: $(@($smp.Tokens).Count). Lost or stopped: $(@($lines3 | Where-Object { $_ -cmatch ' (lost|stopped) ' }) -join ' | ')"
      Add-HostCheck (-not $proc.HasExited) 'The watching keeper is still running after the failed lines: the condition is handled, the keeper does not exit for it (no plant: a keeper that exits for it ends the run before 7 passes)' "It exited with code $($proc.ExitCode)."
    } finally {
      if ($passLock) { $passLock.Dispose() }
      if ($hold) { $hold.Dispose() }
      Stop-Watch $proc
      $smp.Stop()
    }
  } }

  # K2b. Held from before the keeper starts: a ready lease and no tracked holder, 5 passes, exit 0.
  if (Test-Selected 'K2b') { Invoke-HostCase 'K2b' 'keeper.md#trusting-the-record' {
    $h = Initialize-HrHosts $true
    $recordPath = Get-HostRecordPath $pProject
    $before = [IO.File]::ReadAllBytes($recordPath)
    $alias = Get-HostAlias $pProject 'c1'
    $aliasProcs = @(Get-HrAliasProcesses $alias).Count
    $hold = Open-HrHold $recordPath
    if (-not $hold) { Add-HostCheck $false 'The check holds the record before the keeper starts' 'It could not be held in 30 seconds.'; return }
    $smp = Start-HrLaunchSampler
    try {
      $proc = Start-Watch (@('-MaxPasses', '5') + $watchBase) $stub
      $code = Wait-Watch $proc 120
      $smp.Stop()
      $lines = Read-LogLines
      $passes = Split-HrPasses $lines
      Add-HostCheck ($code -eq 0) 'A ready lease, no tracked holder: The keeper ends after 5 passes with exit 0, the failed lines of the 3rd to the 5th pass included (no plant: a keeper that exited 1 for the condition would end the run early)' "The exit code was $code."
      Add-HostCheck ((Get-HrPassCount $lines) -eq 5 -and $passes.Count -eq 6) 'A ready lease, no tracked holder: The log shows 5 passes (the box''s kept line 5 times)' "Passes begun: $(Get-HrPassCount $lines)."
      if ($passes.Count -ne 6) { return }
      Add-HrStretchChecks $passes 5 'none' 'A ready lease, no tracked holder' $plEarly $plNever
      $tries = @(Get-HrStartAttemptLines $lines)
      Add-HostCheck ($tries.Count -eq 0 -and @($smp.Tokens).Count -eq 0 -and (Get-HrAliasProcesses $alias).Count -eq $aliasProcs) "A ready lease, no tracked holder: No pass tries to start a holder on agentspace: no started, backoff, grace or start-failure line, no launch file, and no new stand-in holder ($plStarts)" "Start lines: $($tries -join ' | '). Launch files seen: $(@($smp.Tokens).Count). Holders for agentspace: $((Get-HrAliasProcesses $alias).Count), before $aliasProcs."
      Add-HostCheck ((Test-TreeAlive $h.P) -and (Test-HrSameBytes $before (Read-HrHeldBytes $hold))) "A ready lease, no tracked holder: The stand-in holder runs and the record is unchanged ($plRemoved)" 'The stand-in was stopped or the record changed.'
    } finally { $hold.Dispose() }
  } }

  # K2c. No lease for the host: idle in passes 1 and 2, the failed line in place of it from the 3rd, the holder not stopped.
  if (Test-Selected 'K2c') { Invoke-HostCase 'K2c' 'keeper.md#trusting-the-record' {
    $h = Initialize-HrHosts $false
    $recordPath = Get-HostRecordPath $pProject
    $before = [IO.File]::ReadAllBytes($recordPath)
    $hold = Open-HrHold $recordPath
    if (-not $hold) { Add-HostCheck $false 'The check holds the record before the keeper starts' 'It could not be held in 30 seconds.'; return }
    try {
      $proc = Start-Watch (@('-MaxPasses', '5') + $watchBase) $stub
      $code = Wait-Watch $proc 120
      $lines = Read-LogLines
      $passes = Split-HrPasses $lines
      Add-HostCheck ($code -eq 0) 'No lease, no tracked holder: The keeper ends after 5 passes with exit 0 (no plant: a keeper that exited 1 for the condition would end the run early)' "The exit code was $code."
      if ((Get-HrPassCount $lines) -ne 5 -or $passes.Count -ne 6) { Add-HostCheck $false 'No lease, no tracked holder: The log shows 5 passes (the box''s kept line 5 times)' "Passes begun: $(Get-HrPassCount $lines)."; return }
      Add-HrStretchChecks $passes 5 'idle' 'No lease, no tracked holder' $plEarly $plNever
      Add-HostCheck (@($lines | Where-Object { $_ -cmatch ($logTime + '(started|lost|stopped) ') -and $_ -cmatch ' host=agentspace(\s|\z)' }).Count -eq 0) "No lease, no tracked holder: No pass starts, loses or stops a holder on agentspace (no plant: a host with no lease and no tracked holder starts and loses nothing whether or not its record is held, and a held record is never removed by it)" "Lines: $(@($lines | Where-Object { $_ -cmatch ' host=agentspace(\s|\z)' }) -join ' | ')"
      Add-HostCheck ((Test-TreeAlive $h.P) -and (Test-HrSameBytes $before (Read-HrHeldBytes $hold))) "No lease, no tracked holder: The stand-in holder the held record names is not stopped, and the record is unchanged ($plRemoved)" 'The stand-in was stopped or the record changed.'
    } finally { $hold.Dispose() }
  } }

  # K2d. One-pass runs: each a new process, never a failed line, exit 0; then the hold is let go.
  if (Test-Selected 'K2d') { Invoke-HostCase 'K2d' 'keeper.md#trusting-the-record' {
    Write-Registry @((New-HostRecord $pProject))
    Write-Leases @((New-HostLease $pProject 'c1' $farFuture))
    $h = Start-HostHolder $pProject 'c1'
    $recordPath = Get-HostRecordPath $pProject
    $before = [IO.File]::ReadAllBytes($recordPath)
    $alias = Get-HostAlias $pProject 'c1'
    $aliasProcs = @(Get-HrAliasProcesses $alias).Count
    $hold = Open-HrHold $recordPath
    if (-not $hold) { Add-HostCheck $false 'The check holds the record before the keeper runs' 'It could not be held in 30 seconds.'; return }
    try {
      $codes = @()
      $logs = @()
      foreach ($run in 1..3) { $codes += Invoke-Keeper $now; $logs += , (Read-LogLines) }
      Add-HostCheck (@($codes | Where-Object { $_ -ne 0 }).Count -eq 0) "One-pass runs on a held record: Each of 3 runs in a row exits 0 (no plant: the pass goes on with or without a line)" "Exit codes: $($codes -join ', ')."
      $final = @($logs[2])
      Add-HostCheck ($final.Count -eq 0) "One-pass runs on a held record: Three runs in a row write no line for agentspace's host, and in particular no failed line: the count is not kept between processes ($plOnDisk)" "Log: $($final -join ' | ')"
      Add-HostCheck (@(Get-HrStartAttemptLines $final).Count -eq 0 -and (Get-HrAliasProcesses $alias).Count -eq $aliasProcs -and (Test-TreeAlive $h)) "One-pass runs on a held record: No run tries to start a holder: no started, backoff, grace or start-failure line, no new stand-in holder, and the stand-in holder runs ($plStarts)" "Log: $($final -join ' | '). Holders for agentspace: $((Get-HrAliasProcesses $alias).Count), before $aliasProcs."
      Add-HostCheck (Test-HrSameBytes $before (Read-HrHeldBytes $hold)) "One-pass runs on a held record: The record is not removed and not changed ($plRemoved)" 'The bytes changed.'
      $mark = (Read-LogLines).Count
    } finally { $hold.Dispose() }
    $code = Invoke-Keeper $now
    $after = @(Get-HrLinesAfter $mark)
    Add-HostCheck ($code -eq 0 -and $after.Count -eq 1 -and (Test-HrPKeptLine $after[0])) "The hold let go: A fourth one-pass run reads the record and logs kept for the holder it names, so the quiet of the runs before was the hold's" "Exit $code. New lines: $($after -join ' | ')"
  } }
} finally {
  try {
    Restore-CaseEnvironment
    Stop-RunProcesses
    $leftBehind = @(Get-RunProcesses).Count
  } finally {
    # The run's folder goes whatever the steps above threw, and a throw from them still fails the file after it.
    Remove-KeeperRunHome
  }
}

if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind' -Status PASS }
else { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind' -Status FAIL -Reason "$leftBehind process(es) of this run were still running after the cleanup." }
# The count line of D144 C11 (keeper-common.ps1, Write-CaseLeftoverCount), once, before the summary line.
Write-CaseLeftoverCount
Exit-ConformanceRun
