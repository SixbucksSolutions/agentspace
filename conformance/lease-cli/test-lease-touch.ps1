#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.05-T01-S03, #0432; D153 F7, F11; D156 T10): `agentspace lease touch`, and the
# `touched_at` that `create`, `renew` and `release` write or keep, as a caller sees them. It enforces docs/lease-api.md,
# "agentspace lease touch", "Exit codes and errors" and "Versioning", and docs/state.md, "What a recorded touch adds".
#
# - It drives the program that AGENTSPACE_CMD names, only through the harness, as a separate process, in a throwaway
#   home. It reads the throwaway home's leases.json for touched_at, as docs/state.md documents it, and no real folder.
# - The touch cases need no CA: their records are written whole into the state file between commands, as
#   test-lease-cmd-renew-release.ps1 writes its pending one, each with fixed IDs and aliases of this file's own. The
#   cases of create, renew and release need a ready lease made by create, and are SKIPPED when no throwaway CA could
#   be made.
# - A record is compared member by member through ConvertTo-CcCanonical, never printed: a reason names a member or a
#   count, never a value.
# - From v1.08 a touch or a renew of a ready Linux lease makes one ssh connection to the lease's host (D171 G4), so this check's
#   home opts in to the harness's quiet ssh stand-in (Enable-ConformanceQuietSsh; D172 K7), which exits 0 and records its calls:
#   nothing here reaches a real host, and nothing here needs a box or AWS. The cases of that connection, its arguments, its
#   environment, its failures and its bound, are test-lease-reach.ps1's.
#
# Plants (docs/conformance.md, "v1.05-T01-S03's proof-of-life cases and plants", kt1 to kt7): each result names the
# plant it MUST fail on as (plant kt<n>-<name>), or says (no plant: <why>).
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-lease-touch.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')

$touch = 'lease-api.md#agentspace-lease-touch'
$state = 'state.md#what-a-recorded-touch-adds'
$idA = '7a000000-0000-4000-8000-00000000000a'
$idB = '7b000000-0000-4000-8000-00000000000b'
$idP = '7c000000-0000-4000-8000-00000000000c'
$idE = '7d000000-0000-4000-8000-00000000000d'
$idR = '7e000000-0000-4000-8000-00000000000e'
$idU = '7f000000-0000-4000-8000-00000000000f'
$idN = '70000000-0000-4000-8000-000000000001'
$unknownId = '3b6c1d2e-5f40-4a8b-9c7d-1e2f3a4b5c6d'

# A record as docs/state.md writes one, of project tcase on linux/arm64, so every ready one shares a host. -Touched adds
# touched_at right after created_at.
function New-TcRecord([string]$Id, [string]$State, [int]$ExpiresIn = 3600, [string]$Touched = '') {
  $now = Get-CcNowSecond
  $r = [ordered]@{
    id = $Id; project = 'tcase'; state = $State; platform = 'linux/arm64'; profile = 'agent-linux'; size = 'm'
    ttl_seconds = 28800; created_at = (ConvertTo-CcTime $now.AddHours(-3))
  }
  if ($Touched) { $r['touched_at'] = $Touched }
  if ($State -ne 'pending' -and $State -ne 'unsatisfiable') { $r['expires_at'] = ConvertTo-CcTime $now.AddSeconds($ExpiresIn) }
  if ($State -eq 'ready') { $r['ssh'] = [ordered]@{ host_alias = "agentspace-tcase-$($Id.Substring(0, 8))"; user = 'ubuntu' } }
  if ($State -eq 'released') { $r['released_at'] = ConvertTo-CcTime $now.AddMinutes(-5) }
  if ($State -eq 'unsatisfiable') { $r['reasons'] = @([ordered]@{ code = 'unsupported_size'; message = "Size 'xxl' is not supported." }) }
  $r
}

# The record as it was before, but for touched_at: the problem, or $null when every other member is as it was.
function Get-TcOtherMembersProblem($After, $Before) {
  if (-not $After) { return 'There is no record after the command.' }
  if (-not $Before) { return 'Setup: there was no record before the command.' }
  $copy = ConvertFrom-CcJson (ConvertTo-CcCanonical $After)
  $copy.Remove('touched_at')
  $was = ConvertFrom-CcJson (ConvertTo-CcCanonical $Before)
  $was.Remove('touched_at')
  if ((ConvertTo-CcCanonical $copy) -cne (ConvertTo-CcCanonical $was)) { return 'A member other than touched_at changed.' }
  $null
}

# touched_at is a time of the record's form within [T0, T1]: the problem, or $null.
function Get-TcTouchedProblem($Record, [DateTime]$T0, [DateTime]$T1) {
  if (-not $Record) { return 'There is no record.' }
  if (-not $Record.ContainsKey('touched_at')) { return 'The record has no touched_at.' }
  $t = [string]$Record['touched_at']
  if ($t -cnotmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ\z') { return 'touched_at is not of the form YYYY-MM-DDTHH:MM:SSZ.' }
  $at = ConvertFrom-CcTime $t
  if ($at -lt $T0 -or $at -gt $T1) { return 'touched_at is outside the command''s run.' }
  $null
}

function Get-TcVerdict($Problem) { if ($Problem) { return $Problem } $true }

$lab = New-ConformanceHome
[void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A ready lease's touch or renew makes one ssh (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
try {
  # ---- touch: a ready lease, and the other lease of its host -----------------------------------------------------
  Add-CcRecord $lab (New-TcRecord $idA 'ready')
  Add-CcRecord $lab (New-TcRecord $idB 'ready')
  $beforeA = Get-CcRecord $lab $idA
  $beforeB = ConvertTo-CcCanonical (Get-CcRecord $lab $idB)
  $t0 = Get-CcNowSecond
  $run = Invoke-CcLease $lab @('touch', $idA)
  $t1 = Get-CcNowSecond
  $d = ConvertFrom-CcJson $run.Stdout
  $afterA = Get-CcRecord $lab $idA
  Test-Cc "$touch`: Touch of a ready lease exits 0 with one valid lease document, ready, its own ID (plant kt1-touch-writes-nothing)" {
    if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
    if ($d['state'] -cne 'ready' -or $d['id'] -cne $idA) { return 'The document is not the ready lease asked for.' }
    Get-TcVerdict (Get-TcTouchedProblem $afterA $t0 $t1)
  }
  Test-Cc "$state`: Touch writes the record's touched_at as the time it ran, to the whole second (plant kt1-touch-writes-nothing)" {
    Get-TcVerdict (Get-TcTouchedProblem $afterA $t0 $t1)
  }
  Test-Cc "$touch`: Touch changes no member of the record but touched_at (no plant: no plant of kt1 to kt7 changes another member)" {
    Get-TcVerdict (Get-TcOtherMembersProblem $afterA $beforeA)
  }
  Test-Cc "$touch`: The other lease of the same host is unchanged, member by member (no plant: a touch of one lease writes that lease alone)" {
    if ((ConvertTo-CcCanonical (Get-CcRecord $lab $idB)) -cne $beforeB) { return 'The other record changed.' }
    $true
  }
  Test-Cc "$touch`: The touch document holds no touched_at, and is the lease as get prints it (plant kt5-touch-prints-touch)" {
    if (-not $d) { return "Setup: the touch printed no document: $(Format-CcRun $run)" }
    if ($d.ContainsKey('touched_at') -or ([string]$run.Stdout).Contains('touched_at')) { return 'The document holds touched_at.' }
    $get = Invoke-CcLease $lab @('get', $idA)
    if (-not (Test-CcSuccess $get)) { return "get was not a valid success: $(Format-CcRun $get)" }
    if ((ConvertTo-CcCanonical (ConvertFrom-CcJson $get.Stdout)) -cne (ConvertTo-CcCanonical $d)) { return 'get prints another document.' }
    $true
  }
  Test-Cc "$state`: The state file validates against its schema with touched_at in it (no plant: the state crate's schema)" {
    if (Test-CcStateFile $lab) { $true } else { 'The state file does not validate.' }
  }

  # A record that already holds one has it replaced by the later time.
  Edit-CcRecord $lab $idA { param($rec) $rec['touched_at'] = '2026-01-01T00:00:00Z' }
  $t0 = Get-CcNowSecond
  $run = Invoke-CcLease $lab @('touch', $idA.ToUpperInvariant())
  $t1 = Get-CcNowSecond
  Test-Cc "$touch`: A touch with the ID in upper case replaces an older touched_at with its own time (plant kt1-touch-writes-nothing)" {
    if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
    Get-TcVerdict (Get-TcTouchedProblem (Get-CcRecord $lab $idA) $t0 $t1)
  }

  # ---- touch: a pending lease -------------------------------------------------------------------------------------
  Add-CcRecord $lab (New-TcRecord $idP 'pending')
  $beforeP = Get-CcRecord $lab $idP
  $t0 = Get-CcNowSecond
  $run = Invoke-CcLease $lab @('touch', $idP)
  $t1 = Get-CcNowSecond
  Test-Cc "$touch`: Touch of a pending lease exits 0, prints it pending, and writes its touched_at alone (plant kt7-pending-refused)" {
    if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
    if ((ConvertFrom-CcJson $run.Stdout)['state'] -cne 'pending') { return 'The document is not pending.' }
    $after = Get-CcRecord $lab $idP
    $p = Get-TcTouchedProblem $after $t0 $t1
    if ($p) { return $p }
    Get-TcVerdict (Get-TcOtherMembersProblem $after $beforeP)
  }

  # ---- touch: refused by state, and nothing changes -----------------------------------------------------------------
  Add-CcRecord $lab (New-TcRecord $idE 'ready' -ExpiresIn -60)
  Add-CcRecord $lab (New-TcRecord $idR 'released')
  Add-CcRecord $lab (New-TcRecord $idU 'unsatisfiable')
  foreach ($c in @(
      @{ Id = $idE; State = 'expired'; Tag = '(plant kt2-touch-takes-expired)' },
      @{ Id = $idR; State = 'released'; Tag = '(no plant: kt2 widens the refusal for expired alone)' },
      @{ Id = $idU; State = 'unsatisfiable'; Tag = '(no plant: kt2 widens the refusal for expired alone)' })) {
    $before = Get-CcStateCanonical $lab
    $run = Invoke-CcLease $lab @('touch', $c.Id)
    $after = Get-CcStateCanonical $lab
    $cid = $c.Id; $cstate = $c.State
    Test-Cc "$touch`: Touch of a lease that is $cstate is invalid_state (exit 4) naming $cstate, and changes nothing $($c.Tag)" {
      if (-not (Test-CcFailure $run 4 'invalid_state' @{ lease_id = $cid; state = $cstate })) { return "Not the expected failure: $(Format-CcRun $run)" }
      if ($after -cne $before) { return 'The state file changed.' }
      $true
    }
  }

  $before = Get-CcStateCanonical $lab
  $run = Invoke-CcLease $lab @('touch', $unknownId.ToUpperInvariant())
  Test-Cc "$touch`: Touch of an unknown lease is not_found (exit 3) naming the normalized ID, and changes nothing (no plant: the lookup is shared)" {
    if (-not (Test-CcFailure $run 3 'not_found' @{ lease_id = $unknownId })) { return "Not the expected failure: $(Format-CcRun $run)" }
    if ((Get-CcStateCanonical $lab) -cne $before) { return 'The state file changed.' }
    $true
  }

  # ---- touch: renew's usage errors without --ttl ------------------------------------------------------------------
  foreach ($c in @(
      @{ Line = @('touch'); Exit = 2; Code = 'usage'; Field = 'id' },
      @{ Line = @('touch', $idA, $idB); Exit = 2; Code = 'usage'; Field = '' },
      @{ Line = @('touch', $idA, '--ttl', '8h'); Exit = 2; Code = 'usage'; Field = '' },
      @{ Line = @('touch', '--bogus', $idA); Exit = 2; Code = 'usage'; Field = '' },
      @{ Line = @('touch', 'not-an-id'); Exit = 2; Code = 'invalid_value'; Field = 'id' })) {
    $before = Get-CcStateCanonical $lab
    $run = Invoke-CcLease $lab $c.Line
    $words = ($c.Line | ForEach-Object { if ($_ -cmatch '\A[0-9a-f]{8}-') { '<id>' } else { $_ } }) -join ' '
    $cc = $c
    Test-Cc "$touch`: lease $words is $($c.Code) (exit 2)$(if ($c.Field) { ", field $($c.Field)" } else { ', no field' }), and changes nothing (no plant: the parser is shared)" {
      if (-not (Test-CcFailure $run $cc.Exit $cc.Code)) { return "Not the expected failure: $(Format-CcRun $run)" }
      $e = ConvertFrom-CcJson $run.Stderr
      if ($cc.Field -and [string]$e['field'] -cne $cc.Field) { return 'The field is not the one expected.' }
      if (-not $cc.Field -and $e.ContainsKey('field')) { return 'The error carries a field.' }
      if ((Get-CcStateCanonical $lab) -cne $before) { return 'The state file changed.' }
      $true
    }
  }

  # ---- no output holds touched_at, though records do ---------------------------------------------------------------
  foreach ($line in @(@('get', $idA), @('list'), @('list', '--project', 'tcase'), @('get', $idE))) {
    $run = Invoke-CcLease $lab $line
    $schema = if ($line[0] -ceq 'list') { 'lease-list.output.schema.json' } else { 'lease.output.schema.json' }
    $shown = $line[0]
    Test-Cc "$touch`: $shown prints no touched_at, though the records hold it (no plant: the state crate's no_document_carries_touched_at holds it for every document)" {
      if (-not (Test-CcSuccess $run $schema)) { return "The run was not a valid success: $(Format-CcRun $run)" }
      if (([string]$run.Stdout).Contains('touched_at')) { return 'The output holds touched_at.' }
      $true
    }
  }

  # ---- create, renew and release, with a ready lease made by create ----------------------------------------------
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$state`: create, renew and release of a ready lease" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  }
  else {
    $t0 = Get-CcNowSecond
    $r1 = New-CcReadyLease $lab 'tready'
    $t1 = Get-CcNowSecond
    $id1 = if ($r1.Ok) { [string]$r1.Doc['id'] } else { '' }
    $rec1 = if ($r1.Ok) { Get-CcRecord $lab $id1 } else { $null }
    Test-Cc "$state`: create writes touched_at as its created_at, the same string, and prints no touched_at (plant kt3-create-no-touch)" {
      if (-not $r1.Ok) { return "Setup: create gave $(Format-CcRun $r1.Run)" }
      if ($r1.Doc.ContainsKey('touched_at')) { return 'The create document holds touched_at.' }
      $p = Get-TcTouchedProblem $rec1 $t0 $t1
      if ($p) { return $p }
      if ([string]$rec1['touched_at'] -cne [string]$rec1['created_at']) { return 'touched_at is not the record''s created_at.' }
      $true
    }

    # renew records its own time; the record's created_at stays, so touched_at moves past it.
    Edit-CcRecord $lab $id1 { param($rec) $rec['touched_at'] = '2026-01-01T00:00:00Z' }
    $beforeRenew = Get-CcRecord $lab $id1
    $t0 = Get-CcNowSecond
    $run = if ($r1.Ok) { Invoke-CcLease $lab @('renew', $id1) } else { $null }
    $t1 = Get-CcNowSecond
    Test-Cc "$state`: renew writes touched_at as the renew's time, and prints no touched_at (plant kt4-renew-keeps-touch)" {
      if (-not $r1.Ok) { return "Setup: create gave $(Format-CcRun $r1.Run)" }
      if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
      if (([string]$run.Stdout).Contains('touched_at')) { return 'The renew document holds touched_at.' }
      $after = Get-CcRecord $lab $id1
      $p = Get-TcTouchedProblem $after $t0 $t1
      if ($p) { return $p }
      if ([string]$after['created_at'] -cne [string]$beforeRenew['created_at']) { return 'created_at changed.' }
      $true
    }

    # release keeps it exactly as it read it.
    Edit-CcRecord $lab $id1 { param($rec) $rec['touched_at'] = '2026-02-03T04:05:06Z' }
    $run = if ($r1.Ok) { Invoke-CcLease $lab @('release', $id1) } else { $null }
    Test-Cc "$state`: release of a ready lease keeps touched_at exactly as it read it, and prints no touched_at (plant kt6-release-drops-touch)" {
      if (-not $r1.Ok) { return "Setup: create gave $(Format-CcRun $r1.Run)" }
      if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
      if (([string]$run.Stdout).Contains('touched_at')) { return 'The release document holds touched_at.' }
      $after = Get-CcRecord $lab $id1
      if ([string]$after['state'] -cne 'released') { return 'The record is not released.' }
      if ([string]$after['touched_at'] -cne '2026-02-03T04:05:06Z') { return 'touched_at changed.' }
      $true
    }
  }

  # ---- release of a pending lease, which needs no CA and asks no backend ---------------------------------------------
  $touchedP = [string](Get-CcRecord $lab $idP)['touched_at']
  $run = Invoke-CcLease $lab @('release', $idP)
  Test-Cc "$state`: release of a pending lease keeps its touched_at exactly as it read it (plant kt6-release-drops-touch)" {
    if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
    $after = Get-CcRecord $lab $idP
    if ([string]$after['state'] -cne 'released') { return 'The record is not released.' }
    if (-not $touchedP -or [string]$after['touched_at'] -cne $touchedP) { return 'touched_at changed, or there was none to keep.' }
    $true
  }
  Add-CcRecord $lab (New-TcRecord $idN 'pending')
  $run = Invoke-CcLease $lab @('release', $idN)
  Test-Cc "$state`: release adds no touched_at to a record that lacks it (no plant: no plant adds the member)" {
    if (-not (Test-CcSuccess $run)) { return "The run was not a valid success: $(Format-CcRun $run)" }
    $after = Get-CcRecord $lab $idN
    if ([string]$after['state'] -cne 'released') { return 'The record is not released.' }
    if ($after.ContainsKey('touched_at')) { return 'The release added touched_at.' }
    $true
  }

  Test-Cc "lease-api.md#output: The state file validates against its schema after the run (no plant: the state crate's schema)" {
    if (Test-CcStateFile $lab) { $true } else { 'The state file does not validate.' }
  }
}
catch {
  Write-ConformanceResult -Name 'No unexpected error in test-lease-touch' -Status FAIL -Reason ("It threw: " + ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '\s+', ' '))
}
finally {
  Remove-ConformanceHome -ConformanceHome $lab
}
Exit-ConformanceRun
