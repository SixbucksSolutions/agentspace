#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md and docs/state.md document, with a stand-in for ssh (a program outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE KEEPER'S CASES FOR A HOLDER RECORD THAT IS READ WHOLE AND IS NOT VALID, AND ONE THAT CANNOT BE READ
# (v1.1, E1.1-T01-S02, card #0324; D134's ruling R1 to R4; docs/keeper.md, "Trusting the record", item 1).
# It checks behavior that main's keeper at f8fc9b6 does not have in the removal cases, so it is expected to
# FAIL against that keeper in V1 to V7 (the file is not removed: the read returns "no record" and the turn
# never removes the file of a record that fails item 1), and to PASS V8, which describes what that keeper
# already did with a record it could not read. A keeper that meets D134 MUST pass every line.
#
# The ruling, as keeper.md and D134 state it:
#   R1  The read tells three answers apart: missing; read whole but not valid (item 1: unparseable JSON, a field
#       missing or of the wrong type or form, a bad alias, a platform other than its file's, a PID out of range);
#       and not readable (an I/O error other than not found, such as a sharing violation).
#   R2  A record read whole and not valid is removed by the host's turn, and the pass goes on as with no holder.
#       It names no process, so nothing is stopped or opened.
#   R3  A record that could not be read MUST NOT be removed. The turn goes on as with no holder, and the next
#       pass reads it again.
#   R4  A removal that fails is not retried in the pass, and changes neither the pass's outcome nor its exit.
#       It has no log line of its own. R4 is shown by V9, with a record the keeper can read and cannot delete.
#
# V1 to V7, one case for each kind of item 1 in R1's list, each planting that record on <p>'s host (agentspace)
# with no lease of that host, so no holder is started, and one pass, which MUST exit 0, remove the file, log
# exactly the one line a host with no holder and nothing to do logs (idle ... host=agentspace), and leave a
# running stand-in alone. The stand-in is started for the alias a good record would name, so that a keeper
# that trusted the record's PID would stop it, and the record is built from the stand-in's real PID and
# creation time with ONE fault each:
#   V1  unparseable JSON (the document is cut short)
#   V2  a field missing (lease_id)
#   V3  a field of the wrong type (pid is a string)
#   V4  a field of the wrong form (process_started_at is not YYYY-MM-DDTHH:MM:SS.fffZ)
#   V5  a bad alias (it starts with a hyphen)
#   V6  a platform other than its file's (windows/amd64 in the linux/arm64 host's file)
#   V7  a PID out of range (2147483648, one above the largest)
# V8 holds a valid record open the way a sharing violation does and runs one pass over it: the record MUST be
# kept, the pass MUST go on as with no holder (the same idle line, exit 0), and a second pass, with the file
# free, MUST read it again and stop the holder it names (the lease is not there, so the holder is not
# explained).
#
# V9 holds a record that is not valid (a field of the wrong type) open with FileAccess.Read and FileShare.Read,
# which lets the keeper's read succeed (Rust's std::fs::read opens with share read, write and delete, all
# compatible with a reader that shares read) and makes its removal fail (a delete needs the share this lock
# does not give; the implementer's crate test a_not_valid_record_that_cannot_be_removed_is_left_for_the_next_pass
# holds the file the same way). The pass MUST exit 0 and log only the idle line for the host (R4: the failure
# is not retried, changes neither the outcome nor the exit, and has no line of its own), and the file MUST still
# be there; a second pass, with the handle released, MUST remove it.
#
# The lock of V8 shares only DELETE (FileShare.Delete) with read access: any reader that asks to read the
# file, whatever share mode it uses, gets a sharing violation, while a removal is not itself refused. So a
# keeper that removed an unreadable record would succeed in removing it, and the case shows that it did not.
# A lock that shared nothing would make plant pl02's removal fail with the same violation and hide it.
# The lock is released when the pass ends, and a file whose removal was pending is gone at once.
#
# Plants (conformance/keeper/invalid-record-plants.md): each check names the plant it fails on, or says
# (no plant: <why>), in the form scripts\plant-verdict.ps1 reads.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness)
# with the keeper's own arguments unchanged: <program> -SshExe <stub> -Now <time>. Each runs with a throwaway
# USERPROFILE and state folder, a stub -SshExe, a stand-in guard (AGENTSPACE_GUARD_CMD) and tripwires for aws,
# ssh and scp (keeper-common.ps1's New-CaseHome names all four), and a hosts.json the case writes under the
# throwaway USERPROFILE. Nothing of Terry's real state is read or written. Every write and delete goes through
# Assert-ConformancePath at the call, and only processes this run started are stopped, each by a checked PID
# and creation time.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary
# line; exit 0 when every check passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-unmet-invalid-holder-record.ps1 [-Case <wildcard on a case's ID>]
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

$ivRemoved = 'plant pl01-removal-skipped'
$ivUnreadable = 'plant pl02-unreadable-removed'
$ivFailedRemoval = 'plant pl03-failed-removal-fails'

# The text of a record with one fault, built from a running stand-in's PID and creation time and the alias it runs for.
function Get-IvRecordText([string]$Kind, $Proc, [string]$Alias) {
  $record = [ordered]@{ pid = $Proc.Pid; process_started_at = $Proc.Started; lease_id = (Get-HostLeaseId 'c1'); alias = $Alias }
  switch ($Kind) {
    'unparseable' { return '{"pid":' + $Proc.Pid + ',"process_started_at":"' + $Proc.Started + '","lease_id":' }
    'missing-field' { $record.Remove('lease_id') }
    'wrong-type' { $record['pid'] = [string]$Proc.Pid }
    'wrong-form' { $record['process_started_at'] = '2026-11-17 12:00:00' }
    'bad-alias' { $record['alias'] = '-' + $Alias }
    'other-platform' { $record['platform'] = 'windows/amd64' }
    'pid-out-of-range' { $record['pid'] = 2147483648 }
    default { throw "No such kind: $Kind" }
  }
  ($record | ConvertTo-Json -Compress) + "`n"
}

function Write-IvRecordText([string]$Path, [string]$Text) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $Path), $Text, [Text.UTF8Encoding]::new($false))
}

# The registry of the box and <p>, no lease, and a running stand-in for the alias a good record would name.
function Initialize-IvHost {
  Write-Registry @((New-HostRecord $boxProject), (New-HostRecord $pProject))
  Write-Leases @()
  Start-Stub (Get-HostAlias $pProject 'c1')
}

# The one line a host with no holder and nothing to do logs.
function Test-IvOnlyIdle($Log) { $Log.Count -eq 1 -and (Test-IdleLine $Log[0] $pProject) }

  $variants = @(
    @('V1', 'unparseable', 'The document is not parseable JSON'),
    @('V2', 'missing-field', 'A field (lease_id) is missing'),
    @('V3', 'wrong-type', 'A field has the wrong type (pid is a string)'),
    @('V4', 'wrong-form', 'A field has the wrong form (process_started_at is not YYYY-MM-DDTHH:MM:SS.fffZ)'),
    @('V5', 'bad-alias', 'The alias is bad (it starts with a hyphen)'),
    @('V6', 'other-platform', 'The platform is not its file''s (windows/amd64 in a linux/arm64 host''s file)'),
    @('V7', 'pid-out-of-range', 'The PID is out of range (2147483648)')
  )
  foreach ($variant in $variants) {
    $id = $variant[0]
    $kind = $variant[1]
    $what = $variant[2]
    if (-not (Test-Selected $id)) { continue }
    Invoke-HostCase $id 'keeper.md#trusting-the-record' {
      $proc = Initialize-IvHost
      $path = Get-HostRecordPath $pProject
      Write-IvRecordText $path (Get-IvRecordText $kind $proc (Get-HostAlias $pProject 'c1'))
      $code = Invoke-Keeper $now
      $log = Read-LogLines
      Add-HostCheck ($code -eq 0) "$what`: The pass exits 0 (no plant: a pass that goes on as with no holder exits 0 whether it removed the file or not)" "The exit code was $code."
      Add-HostCheck (-not (Test-Path -LiteralPath $path)) "$what`: The record is removed ($ivRemoved)" 'The file is still there.'
      Add-HostCheck (Test-IvOnlyIdle $log) "$what`: The pass goes on as with no holder: one idle line for host=agentspace, nothing started, kept, lost or stopped (no plant: skipping the removal leaves the turn's lines as they were)" "Log: $($log -join ' | ')"
      Add-HostCheck (Test-TreeAlive $proc) "$what`: The stand-in is left running, so no process was stopped (no plant: a skipped removal stops nothing)" 'The stand-in was stopped.'
    }
  }

  # V8. A valid record that cannot be opened to read is not removed, and the next pass reads it again.
  if (Test-Selected 'V8') { Invoke-HostCase 'V8' 'keeper.md#trusting-the-record' {
    $proc = Initialize-IvHost
    $path = Get-HostRecordPath $pProject
    $alias = Get-HostAlias $pProject 'c1'
    $record = [ordered]@{ pid = $proc.Pid; process_started_at = $proc.Started; lease_id = (Get-HostLeaseId 'c1'); alias = $alias }
    Write-IvRecordText $path (($record | ConvertTo-Json -Compress) + "`n")
    $before = [IO.File]::ReadAllBytes($path)
    $lock = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $runHome -Path $path), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Delete)
    try { $code = Invoke-Keeper $now } finally { $lock.Dispose() }
    $log = Read-LogLines
    Add-HostCheck ($code -eq 0) 'A record held open: The pass exits 0 (no plant: the pass goes on with or without a removal)' "The exit code was $code."
    $kept = (Test-Path -LiteralPath $path -PathType Leaf) -and [Linq.Enumerable]::SequenceEqual([byte[]]$before, [byte[]][IO.File]::ReadAllBytes($path))
    Add-HostCheck $kept "A record held open: The record is not removed and not changed ($ivUnreadable)" 'The file is gone or its bytes changed.'
    Add-HostCheck (Test-IvOnlyIdle $log) 'A record held open: The pass goes on as with no holder: one idle line for host=agentspace, nothing started, kept, lost or stopped (no plant: the removal leaves the turn''s lines as they were)' "Log: $($log -join ' | ')"
    Add-HostCheck (Test-TreeAlive $proc) 'A record held open: The stand-in is left running (no plant: a removal stops nothing)' 'The stand-in was stopped.'
    $mark = $log.Count
    $code = Invoke-Keeper $now
    $log = Read-LogLines
    $new = @(if ($log.Count -gt $mark) { $log[$mark..($log.Count - 1)] })
    Add-HostCheck ($code -eq 0) 'The next pass, with the file free: It exits 0 (no plant: it exits 0 with or without the record)' "The exit code was $code."
    Add-HostCheck ($new.Count -eq 1 -and (Test-HostLine $new[0] 'stopped' (Get-HostLeaseId 'c1') $alias ([string]$proc.Pid) $pProject)) "The next pass, with the file free: It reads the record again and stops the holder it names, logging stopped ($ivUnreadable)" "New lines: $($new -join ' | ')"
    Add-HostCheck (Wait-Until { -not (Test-Alive $proc.Process) } 30) "The next pass, with the file free: The stand-in is stopped ($ivUnreadable)" 'The stand-in is still running.'
    Add-HostCheck (-not (Test-Path -LiteralPath $path)) 'The next pass, with the file free: The record is removed, with the holder (no plant: a stopped holder''s record is removed with or without an earlier removal)' 'The file is still there.'
  } }
  # V9. A record that is not valid and cannot be removed is left for the next pass, which removes it (R4).
  if (Test-Selected 'V9') { Invoke-HostCase 'V9' 'keeper.md#trusting-the-record' {
    $proc = Initialize-IvHost
    $path = Get-HostRecordPath $pProject
    Write-IvRecordText $path (Get-IvRecordText 'wrong-type' $proc (Get-HostAlias $pProject 'c1'))
    $lock = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $runHome -Path $path), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try { $code = Invoke-Keeper $now; $leftWhileHeld = Test-Path -LiteralPath $path -PathType Leaf } finally { $lock.Dispose() }
    $log = Read-LogLines
    Add-HostCheck ($code -eq 0) "A not-valid record that cannot be removed: The pass exits 0 ($ivFailedRemoval)" "The exit code was $code."
    Add-HostCheck $leftWhileHeld 'A not-valid record that cannot be removed: The record is still there (no plant: the removal fails while the file is held, whatever the keeper does after it)' 'The file is gone.'
    Add-HostCheck (Test-IvOnlyIdle $log) "A not-valid record that cannot be removed: The pass goes on as with no holder: one idle line for host=agentspace and no line for the failed removal ($ivFailedRemoval)" "Log: $($log -join ' | ')"
    Add-HostCheck (Test-TreeAlive $proc) 'A not-valid record that cannot be removed: The stand-in is left running (no plant: a failed removal stops nothing)' 'The stand-in was stopped.'
    $mark = $log.Count
    $code = Invoke-Keeper $now
    $log = Read-LogLines
    $new = @(if ($log.Count -gt $mark) { $log[$mark..($log.Count - 1)] })
    Add-HostCheck ($code -eq 0) 'The next pass, with the file free: It exits 0 (no plant: it exits 0 with or without the record)' "The exit code was $code."
    Add-HostCheck (-not (Test-Path -LiteralPath $path)) "The next pass, with the file free: The record is removed ($ivRemoved)" 'The file is still there.'
    Add-HostCheck ($new.Count -eq 1 -and (Test-IdleLine $new[0] $pProject)) 'The next pass, with the file free: It logs one idle line for host=agentspace and nothing else (no plant: removing the record logs nothing)' "New lines: $($new -join ' | ')"
    Add-HostCheck (Test-TreeAlive $proc) 'The next pass, with the file free: The stand-in is left running (no plant: a removal stops nothing)' 'The stand-in was stopped.'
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
