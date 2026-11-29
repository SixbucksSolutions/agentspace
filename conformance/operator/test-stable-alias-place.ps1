#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of a provisioning run's `place_pending` and the project's stable alias it writes (E1.0-T00-S02,
# card #0284; D118; docs/state.md, "A project's stable alias", writer 2, and "Creation, in order"; docs/driver.md,
# "place_pending", step 2.6; docs/operator.md, "provision", step 9), run through the test seam as
# test-unmet-host-provision-place.ps1 runs it. The lease CLI's writers are in
# conformance/lease-cli/test-stable-alias-lease-commands.ps1.
#
# Each case names, in its name, the plant of the dev lead's table it is meant to fail on, as (plant plNN-name), or says
# (no plant):
#   pl02-place   place_pending writes no stable alias
#   pl13-mark    the owner mark is written in another form than S-MARK's
#   pl14-copy    the copy changes another line than the first two
#   pl06-platform / pl07-arm64-name  the name is wrong for the project and platform
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1, a lease state
# file seeded with `pending` leases of the project (and one of another project and one `released`), and runs
# `provision -Host agentspace` against a healthy stand-in `aws`, `ssh` and `scp`, so that the run reaches step 9. It
# then reads the ssh folder's agentspace.d.
#
#   1. Both pending leases placed: the stable alias agentspace-project.agentspace is made, by the lease that the spec
#      chooses from the records the run left (the latest expires_at, then the newest created_at, then the greatest ID),
#      a copy of that lease's alias file with its first two lines replaced; and agentspace.d holds no other stable alias
#      and no other file than the lease aliases and the host's operator alias (P11 b).
#   2. A lease whose alias is a foreign file stays pending and the other is placed: the stable alias is made from the
#      placed one, and is not made for the lease that stayed pending.
#   3. A stable alias that cannot be written (a person's file at its place): both leases are still placed, the run exits
#      0, the person's file is left as it was, and the run's log holds one more `place` line than a run with no failure
#      (S-RUNLOG; operator.md's text of that line is the implementer's, so the check counts the lines and does not read
#      the line).
#   4. The checker, on planted records: the choice function returns the lease each rule picks.
#
# Not here: a windows/amd64 or linux/amd64 run. Its stable alias, agentspace-project.<project>.<os>-<arch>, is shown by
# the lease CLI's check on real leases and on seeded records; a run for another platform needs a host record of that
# platform and a stand-in scenario of its own.
#
# SAFETY. See test-unmet-host-provision.ps1. Every write goes through Assert-ConformancePath at the call. The CA is the
# harness's throwaway one: no lease is signed with a real CA. No AWS call is made.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-stable-alias-place.ps1
# Time: about 30 seconds.
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')
. (Join-Path $PSScriptRoot '..\lease-cli\lease-check-support.ps1')
. (Join-Path $PSScriptRoot '..\lease-cli\lease-stable-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'state.md#a-projects-stable-alias'
$drv = 'driver.md#place_pending'
$arm = 'linux/arm64'
$id1 = '11111111-1111-4111-8111-111111111111'
$id2 = '22222222-2222-4222-8222-222222222222'
$idOther = '33333333-3333-4333-8333-333333333333'
$idReleased = '44444444-4444-4444-8444-444444444444'
$stableName = 'agentspace-project.agentspace'
$startSteps = 'run begun,deploy done,start done,sync done,bootstrap done,record done'
function Get-LeaseAliasOf([string]$Id, [string]$Project = 'agentspace') { "agentspace-$Project-$($Id.Substring(0, 8))" }

function Get-SeedLeaseRecords {
  @((New-HpLeaseRecord -Id $id1), (New-HpLeaseRecord -Id $id2), (New-HpLeaseRecord -Id $idOther -Project 'other'), (New-HpLeaseRecord -Id $idReleased -State 'released'))
}
function Initialize-SeedHome($H, $S) {
  $rec = New-HpRecord 'agentspace' 'ready' $script:HpHostId '2026-01-01T00:00:00Z'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($rec))
  Set-HpLeases $H (Get-SeedLeaseRecords)
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @((Get-HpBootstrapRule)) }
}
# The names in agentspace.d that are neither a stable alias nor a lease alias a case expects nor the host's operator alias.
function Get-OtherNameProblems($H, [string[]]$LeaseAliases) {
  $p = [System.Collections.Generic.List[string]]::new()
  $st = Get-SaDirState $H
  foreach ($n in $st.Others) { if ($LeaseAliases -cnotcontains $n -and $n -cnotmatch '\Aagentspace-host\.[a-z0-9.-]+\z') { $p.Add('There is a file in agentspace.d that is neither a lease alias, a stable alias nor the host''s operator alias') } }
  foreach ($a in $LeaseAliases) { if ($st.Others -cnotcontains $a) { $p.Add('A placed lease''s alias file is missing from agentspace.d') } }
  , $p
}
function Get-StablePath($H) { Join-Path (Join-Path $H.SshDir 'agentspace.d') $stableName }

# ---- 4. The checker, on planted records --------------------------------------------------------------------------
$planted = New-ConformanceHome
try {
  $now = [DateTime]::UtcNow
  function New-PlantedRecord([string]$Id, [string]$Created, [string]$Expires, [string]$State = 'ready', [string]$Project = 'agentspace', [string]$Platform = $arm, [string]$Driver = 'ec2') {
    $r = [ordered]@{ id = $Id; project = $Project; state = $State; platform = $Platform; profile = 'agent-linux'; size = 'm'; ttl_seconds = 3600; created_at = $Created; expires_at = $Expires }
    if ($Driver) { $r['driver'] = $Driver }
    $r
  }
  function Get-PlantedChoice($Records) {
    Write-CcState $planted ([ordered]@{ version = 0; leases = @($Records) })
    Get-SaChosenId -Lab $planted -Project 'agentspace' -Platform $arm -Now $now
  }
  $t = { param($s) ConvertTo-CcTime $now.AddSeconds($s) }
  $future = & $t 3600; $later = & $t 7200; $past = & $t (-60); $c1 = & $t (-600); $c2 = & $t (-300)
  $tests = @(
    @{ Name = 'the latest expires_at wins over the newest created_at'; Want = $id1; Records = @((New-PlantedRecord $id1 $c1 $later), (New-PlantedRecord $id2 $c2 $future)) },
    @{ Name = 'with the same expires_at, the newest created_at wins'; Want = $id2; Records = @((New-PlantedRecord $id1 $c1 $future), (New-PlantedRecord $id2 $c2 $future)) },
    @{ Name = 'with the same expires_at and created_at, the greatest ID wins, in either order'; Want = $id2; Records = @((New-PlantedRecord $id2 $c1 $future), (New-PlantedRecord $id1 $c1 $future)) },
    @{ Name = 'a lease past its expires_at is passed over'; Want = $id2; Records = @((New-PlantedRecord $id1 $c1 $past), (New-PlantedRecord $id2 $c2 $future)) },
    @{ Name = 'a lease that is not stored ready is passed over'; Want = $id2; Records = @((New-PlantedRecord $id1 $c1 $later 'released'), (New-PlantedRecord $id2 $c2 $future)) },
    @{ Name = 'a lease of another project or platform is passed over'; Want = $id2; Records = @((New-PlantedRecord $id1 $c1 $later 'ready' 'other'), (New-PlantedRecord $idOther $c1 $later 'ready' 'agentspace' 'windows/amd64'), (New-PlantedRecord $id2 $c2 $future)) },
    @{ Name = 'a lease of no lease is the empty choice'; Want = ''; Records = @((New-PlantedRecord $id1 $c1 $past)) })
  foreach ($c in $tests) {
    $got = Get-PlantedChoice $c.Records
    $name = "The checker: The choice function picks the right lease when $($c.Name)"
    if ($got -ceq $c.Want) { Write-ConformanceResult -Name $name -Status PASS } else { Write-ConformanceResult -Name $name -Status FAIL -Reason 'It picked another lease.' }
  }
} catch {
  Write-ConformanceResult -Name 'The checker: The choice function ran without an unexpected error' -Status FAIL -Reason ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '\s+', ' ')
} finally {
  Remove-ConformanceHome -ConformanceHome $planted
}

# ---- 1. Both leases placed ---------------------------------------------------------------------------------------
Invoke-HpInHome -Name "${drv}: a stable alias is written for the placed leases" -Body {
  param($h, $s)
  Initialize-SeedHome $h $s
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $log = Read-HpLog $h 'agentspace'
  $aliases = @((Get-LeaseAliasOf $id1), (Get-LeaseAliasOf $id2))
  $chosen = Get-SaChosenId -Lab $h -Project 'agentspace' -Platform $arm
  $runOk = (Get-HpLogShape $log) -ceq "$startSteps,place done placed=2,run done" -and $r.ExitCode -eq 0

  $p = New-HpProblems
  if (-not $runOk) { $p.Add('Setup: the run did not place both leases and finish') }
  elseif (-not (Test-Path -LiteralPath (Get-StablePath $h) -PathType Leaf)) { $p.Add('There is no agentspace-project.agentspace') }
  Write-HpProblems "${sec}: A provisioning run that places pending leases writes the project's stable alias, agentspace-project.<project> in agentspace.d (plant pl02-place)" $p

  $p = New-HpProblems
  if (-not $runOk) { $p.Add('Setup: the run did not place both leases and finish') }
  else { foreach ($x in (Get-OtherNameProblems $h $aliases)) { $p.Add($x) }; foreach ($x in (Get-SaStableSetProblems -Stable (Get-SaDirState $h).Stable -Expected @($stableName))) { $p.Add($x) } }
  Write-HpProblems "${sec}: agentspace.d holds the two placed leases' alias files, the host's operator alias and the one stable alias, each stable alias by its owner mark and name, and no other file (plant pl02-place; P11 b)" $p

  $p = New-HpProblems
  if (-not $runOk) { $p.Add('Setup: the run did not place both leases and finish') }
  elseif (-not $chosen) { $p.Add('Setup: no lease is chosen from the records the run left') }
  else { foreach ($x in (Get-SaCopyProblems -Lab $h -Project 'agentspace' -Platform $arm -LeaseId $chosen)) { $p.Add($x) } }
  Write-HpProblems "${sec}: The stable alias is a copy of the alias file of the placed lease that expires last (ties by the newest created_at, then the greatest ID), with its first two lines replaced and every other byte kept (plants pl02-place, pl13-mark, pl14-copy)" $p

  $p = New-HpProblems
  $bytes = Get-SaBytes (Get-StablePath $h)
  if ($null -eq $bytes) { $p.Add('There is no stable alias') }
  elseif ((Split-SaBytes $bytes).First -cne (Get-SaMarkLine -Project 'agentspace' -Platform $arm)) { $p.Add('The first line is not the owner mark') }
  Write-HpProblems "${sec}: The stable alias's first line is exactly the owner mark, agentspace and linux/arm64 with its slash, then the fixed comment (plants pl02-place, pl13-mark)" $p

  $p = New-HpProblems
  if ($null -eq $bytes) { $p.Add('There is no stable alias') }
  else {
    $ls = (Split-SaBytes $bytes)
    if ($ls.Second -cne "Host $stableName") { $p.Add('The Host line is not Host and the stable name') }
    $pc = @(([Text.UTF8Encoding]::new($false).GetString($bytes) -split "`n") | Where-Object { $_ -like '  ProxyCommand *' })
    if ($pc.Count -ne 1 -or -not ($pc[0].EndsWith(' ' + (Get-LeaseAliasOf $chosen)))) { $p.Add('The ProxyCommand line does not end with the chosen lease''s own alias') }
  }
  Write-HpProblems "${sec}: The stable alias's Host line names the stable alias, and its one ProxyCommand line still names the chosen lease's own alias (plants pl02-place, pl14-copy)" $p
}

# ---- 2. One lease placed, one left pending ---------------------------------------------------------------------------
Invoke-HpInHome -Name "${drv}: a stable alias when one lease cannot be placed" -Body {
  param($h, $s)
  Initialize-SeedHome $h $s
  $foreign = [Text.UTF8Encoding]::new($false).GetBytes("# a person's own file`nHost mine`n")
  Write-HpBytes -H $h -Path (Get-HpAliasFile $h (Get-LeaseAliasOf $id2)) -Bytes $foreign
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $log = Read-HpLog $h 'agentspace'
  $placed = (Get-HpLogShape $log) -ceq "$startSteps,place done placed=1,place failed,run done" -and $r.ExitCode -eq 0
  $p = New-HpProblems
  if (-not $placed) { $p.Add('Setup: the run did not place exactly the one lease and finish') }
  else { foreach ($x in (Get-SaCopyProblems -Lab $h -Project 'agentspace' -Platform $arm -LeaseId $id1)) { $p.Add($x) } }
  Write-HpProblems "${sec}: When one lease cannot be placed, the stable alias is still written from the lease that was, and no lease that stayed pending is pointed at (plants pl02-place, pl14-copy)" $p

  $p = New-HpProblems
  if (-not $placed) { $p.Add('Setup: the run did not place exactly the one lease and finish') }
  else { foreach ($x in (Get-SaStableSetProblems -Stable (Get-SaDirState $h).Stable -Expected @($stableName))) { $p.Add($x) } }
  Write-HpProblems "${sec}: The one stable alias is the project's, and no stable alias is made for the other project's pending lease or for the released one (plant pl02-place)" $p
}

# ---- 3. The stable alias cannot be written -----------------------------------------------------------------------------
Invoke-HpInHome -Name "${drv}: a stable alias that cannot be written" -Body {
  param($h, $s)
  Initialize-SeedHome $h $s
  $person = [Text.UTF8Encoding]::new($false).GetBytes("# my own alias for this project`nHost agentspace-project.agentspace`n  User me`n")
  Write-HpBytes -H $h -Path (Get-StablePath $h) -Bytes $person
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $log = Read-HpLog $h 'agentspace'
  $shape = Get-HpLogShape $log
  $recs = @(Read-HpLeases $h)
  $readyBoth = @($recs | Where-Object { $_['id'] -in $id1, $id2 -and $_['state'] -ceq 'ready' }).Count -eq 2

  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (-not $readyBoth) { $p.Add('A lease was not left ready: a failed write of the stable alias fails no placement') }
  Write-HpProblems "${sec}: A stable alias that cannot be written (a person's file at its place) fails no placement: the run exits 0 and both leases are ready, as without the failure (no plant: a failed write fails no placement)" $p

  $p = New-HpProblems
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-StablePath $h)) $person)) { $p.Add('The person''s file was changed or removed') }
  Write-HpProblems "${sec}: A person's file at the stable alias's place is left as it was, byte for byte (no plant: state.md, step 2 of a write)" $p

  $p = New-HpProblems
  $placeLines = @($log.Lines | Where-Object { $_.Ok -and $_.Step -eq 'place' })
  if ($shape -cnotlike "*place done placed=2*run done") { $p.Add('The log does not show both leases placed and the run done') }
  if ($placeLines.Count -ne 2) { $p.Add("The log holds $($placeLines.Count) place lines, not place done and the one line for the failed write") }
  Write-HpProblems "${sec}: The run's log names a failed write of the stable alias in one more place line than a run with no failure (S-RUNLOG; plant pl02-place)" $p
}

Exit-ConformanceRun
