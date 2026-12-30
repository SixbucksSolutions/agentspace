#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# EXPECTED TO FAIL against the installed v1.4 programs, which answer a first lease on a `ready` host `ready` at once and
# know no `--wait`. A v1.05 build MUST pass every result line.
#
# A conformance check under D34: it drives the lease CLI only as a separate process, through what docs/lease-api.md,
# docs/driver.md and docs/state.md document, with v0.07's recording stand-in for the provisioning run (a program outside
# agentspace). See docs/conformance.md. Cases of E1.05-T01-S01 (card #0429), a lease is `ready` only when its host takes
# SSH, and `--wait`, each named by its row in docs/driver.md, "Conformance cases for v1.05" (D153 F1 and F2; D156 T4 to
# T7). Their IDs are K1 and on, a letter no other section uses:
#   K1   A first lease at exactly the host's size, on a `ready` record with no other live `ready` lease of the project on
#        the platform, answers `pending` (no expires_at, ssh or reasons), makes no lease folder or alias file, starts the
#        stand-in once with exactly `provision -Host <project>` (and `-Platform <os/arch>` off linux/arm64), and leaves
#        the record `ready` with its instance_type, last_attempt_at set within the run and last_success_at removed. On
#        linux/arm64 and on linux/amd64.
#   K2   With a live `ready` lease of the project on the platform, the same create answers `ready` at once, starts
#        nothing and leaves the registry as it was.
#   K3   A lease that does not hold the host leaves a first lease `pending`, with a run started: an expired `ready` lease
#        of the project, a released one, an unsatisfiable one, a live `ready` one of the project on another platform,
#        and a live `ready` one of another project.
#   K4   A start whose run places nothing leaves the lease `pending`, and a get within 5 minutes starts nothing more
#        (D77) and leaves the registry as it was.
#   K5   `get --wait` on a `pending` lease returns once the lease is `ready`, exit 0, before the bound: the case
#        rewrites the stored lease to `ready` under the lease state lock a few seconds after the get starts.
#   K6   Once the bound has passed (AGENTSPACE_WAIT_SECONDS 6; the wait ends at its first read past the bound, never
#        before it, D156 T12), `get --wait` and `create --wait` print the `pending` document, exit 0, after at least
#        the bound and well under 1800 seconds; a `create --wait` answered `ready` or `unsatisfiable` returns at once.
#   K7   `--wait` twice, or with a value, is `usage` with field `wait` on create and on get (D156 T5); on renew, release
#        and list it is an unknown option, `usage` with no field. Such an error validates against contract v3's error
#        schema (schemas\error.output.schema.json) and not against v2's (schemas\v2\error.output.schema.json).
#   K8   A wait never takes the lease state lock: with the case holding leases.lock, `get --wait` still returns once
#        the bound has passed; `create --wait`'s own create still waits for the lock (lease-api.md, "Concurrency and
#        atomicity"), and its bound counts from the command's start, so with the lock held 8 seconds and a bound of 6
#        it returns at its first read after the create, in under 12 seconds.
#
# Each case carries its plant tag in the form scripts\plant-verdict.ps1 reads, `(plant <id>-<name>)`,
# `(plants <id>-<name>, <id>-<name>)` or `(no plant: <why>)`, each tag under 32 characters. The plants are one edit under
# crates\ each, made by conformance\lease-cli\plants\make-ready-plants.ps1 in a `git archive` extraction and never in a
# worktree; their table is in conformance\lease-cli\plants\README.md, "The v1.05 ready plants":
#   rr1-ready-unheld          Row 3 answers `ready` with no other live `ready` lease: F1 is not applied.
#   rr2-pending-when-held     Row 3 answers `pending` even with another live `ready` lease: F1 is applied always.
#   rr3-expired-holds         An expired `ready` lease counts as holding the host for F1.
#   rr4-platform-holds        A live `ready` lease of the project on another platform counts as holding the host for F1.
#   rr5-start-ignores-spacing F1's `pending` starts a run on every read, D77's 5 minutes ignored.
#   rr6-wait-ignored          `--wait` is read and ignored: the command answers at once.
#   rr7-bound-ignored         AGENTSPACE_WAIT_SECONDS is ignored: the bound is always 1800 seconds.
#   rr8-wait-twice-ok         A second `--wait` is accepted.
#   rr9-wait-value-ok         `--wait=<x>` is accepted.
#   rr10-wait-other-cmds      `--wait` is accepted, and ignored, by renew, release and list.
#   rr11-wait-takes-lock      Each poll of a wait takes the lease state lock.
#   rr12-wait-full-bound      A `create --wait` answered `ready` or `unsatisfiable` waits the bound before it prints.
#   rr13-wait-from-create     `create --wait` counts its bound from the end of its create, not from the command's start.
#
# Sections enforced: driver.md "On a ready host" and "Starting a provisioning run"; lease-api.md "agentspace lease
# create", "agentspace lease get", "Command lines", "Concurrency and atomicity", "Environment" and "Changes in v1.05,
# within v3"; state.md "The host registry", "The lease state file" and "The lease state lock".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a real
# run: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given
# and makes no host. Every write calls Assert-ConformancePath at the call; K5's background step writes only the lease
# state file and takes only leases.lock, both paths checked by Assert-ConformancePath before the step starts. A stand-in
# still running at a case's end is stopped by its recorded PID only (Use-PvLab). A failure reason never quotes a value the
# stand-in captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-lease-ready-means-running.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 3 minutes (each case that waits out the bound of 6 seconds returns at its first poll past it, about 10
# seconds, and a stand-in that MUST NOT start is watched for 3 seconds).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')

$script:KrProject = 'krcase'
$script:KrArm = 'linux/arm64'
$script:KrAmd = 'linux/amd64'
# The bound a case gives AGENTSPACE_WAIT_SECONDS for a wait it lets run out, and the bound for a wait that MUST end
# before it. Both are whole seconds in 1 to 1800 (D156 T6).
$script:KrShortBound = 6
$script:KrLongBound = 60
$onReady = 'driver.md#on-a-ready-host'
$starting = 'driver.md#starting-a-provisioning-run'
$createSec = 'lease-api.md#agentspace-lease-create'
$getSec = 'lease-api.md#agentspace-lease-get'
$usageSec = 'lease-api.md#command-lines'
$lockSec = 'lease-api.md#concurrency-and-atomicity'

# --- What the cases write ---------------------------------------------------------------------------------------

# One host record of the project, in state.md's order: project, platform (off linux/arm64), stack, state, instance_id,
# instance_type, last_attempt_at, last_success_at. State is always `ready` here, and the ID the harness's made-up one, by
# which a ready create names its host (#0585; D210 Y4).
function New-KrHost {
  param([Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$InstanceType, [string]$LastAttemptAt, [string]$LastSuccessAt)
  $s = '{"project":"' + $script:KrProject + '"'
  if ($Platform -cne $script:KrArm) { $s += ',"platform":"' + $Platform + '"' }
  $s += ',"stack":"' + (Get-LpStack -Project $script:KrProject -Platform $Platform) + '","state":"ready","instance_id":"' + $script:ConformanceInstanceId + '","instance_type":"' + $InstanceType + '"'
  if ($LastAttemptAt) { $s += ',"last_attempt_at":"' + $LastAttemptAt + '"' }
  if ($LastSuccessAt) { $s += ',"last_success_at":"' + $LastSuccessAt + '"' }
  return $s + '}'
}

# Writes hosts.json with swimcoach's record and the records given, and returns them.
function Set-KrHosts {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Records)
  [void](Set-LpHosts -Lab $Lab -Records $Records)
  return , $Records
}

# One stored lease record (state.md, "The lease state file") of the EC2 driver, in the form of its state, for the platform
# given. A `ready` record has an alias in the project's form, which no file backs: place reads only the record.
function New-KrLease {
  param(
    [Parameter(Mandatory)][ValidateSet('pending', 'ready', 'released', 'unsatisfiable')][string]$State,
    [string]$Project = $script:KrProject, [string]$Platform = $script:KrArm, [int]$CreatedAgo = 60, [string]$ExpiresAt, [string]$ReleasedAt
  )
  $id = [guid]::NewGuid().ToString('D').ToLowerInvariant()
  $r = [ordered]@{
    id = $id; project = $Project; state = $State; platform = $Platform; profile = $script:LpPlatform[$Platform].Profile
    size = 'm'; ttl_seconds = 3600; created_at = (Get-LpTime (-$CreatedAgo))
  }
  if ($ExpiresAt) { $r['expires_at'] = $ExpiresAt }
  if ($ReleasedAt) { $r['released_at'] = $ReleasedAt }
  if ($State -ceq 'ready') { $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-$($id.Substring(0, 8))"; user = $script:LpPlatform[$Platform].User } }
  if ($State -ceq 'unsatisfiable') { $r['reasons'] = @([ordered]@{ code = 'no_capacity'; message = (Get-LpSmallerMessage $Project 'm') }) }
  $r['driver'] = $script:LpDriver
  return $r
}

# The usual seed of a wait case: the project's linux/arm64 record `ready` at the m type, with a run started a minute ago
# (so none is due for 4 minutes, D77), and one stored `pending` lease of it. Returns the lease.
function Initialize-KrPending {
  param([Parameter(Mandatory)]$Lab)
  [void](Set-KrHosts -Lab $Lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $script:LpPlatform[$script:KrArm].Type['m'] -LastAttemptAt (Get-PvAgo 60))))
  $lease = New-KrLease -State 'pending'
  Set-LpLeases -Lab $Lab -Records @($lease)
  return $lease
}

# --- What a case compares ------------------------------------------------------------------------------------------

# The problems with the project's record after a start: still `ready`, its instance_type kept, last_attempt_at within
# [$Start, $End], no last_success_at, and the whole registry exactly swimcoach's record and the record so changed.
function Get-KrStartedRecordProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$InstanceType, [Parameter(Mandatory)][DateTime]$Start, [Parameter(Mandatory)][DateTime]$End)
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-PvHostsFileProblems -Lab $Lab)) { $p.Add($x) }
  $rec = Get-LpHostRecord -Lab $Lab -Project $script:KrProject -Platform $Platform
  if ($null -eq $rec) { $p.Add('hosts.json holds no record of the project on the platform'); return , $p }
  if ($rec['state'] -cne 'ready') { $p.Add('The record is no longer ready') }
  if ($rec['instance_type'] -cne $InstanceType) { $p.Add('The record''s instance_type changed') }
  if ($rec.ContainsKey('last_success_at')) { $p.Add('The record still has last_success_at') }
  $time = [string]$rec['last_attempt_at']
  if (-not (Test-PvTimeBetween -Time $time -Before $Start -After $End)) { $p.Add('last_attempt_at is not within the command''s run'); return , $p }
  $want = New-LpHostsText -Records @((New-KrHost -Platform $Platform -InstanceType $InstanceType -LastAttemptAt $time))
  foreach ($x in (Get-PvHostsTextProblems -Lab $Lab -Expected $want)) { $p.Add($x) }
  return , $p
}

# The problems with a run's whole seconds against a window: at least $AtLeast, and under $Under.
function Get-KrSecondsProblems {
  param([Parameter(Mandatory)]$Run, [double]$AtLeast = 0, [Parameter(Mandatory)][double]$Under, [string]$What = 'The command')
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.Seconds -lt $AtLeast) { $p.Add("$What returned after $([Math]::Round($Run.Seconds, 1)) seconds, before $AtLeast") }
  if ($Run.Seconds -ge $Under) { $p.Add("$What returned after $([Math]::Round($Run.Seconds, 1)) seconds, not under $Under") }
  return , $p
}

# Starts a step of this process that, after $DelaySeconds, takes leases.lock as state.md says every implementation does
# (open with no sharing, waiting while another holds it, for at most 20 seconds), rewrites the record $Id of the lease state
# file as `ready` (expires_at an hour ahead, ssh in the project's form, every other member of the record and of the
# file as it was), writes the file compact with one line feed, and lets go of the lock. Both paths are checked at this call. Returns the job, which returns
# 'rewritten' or what stopped it, never a value it read.
function Start-KrReadyRewrite {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][int]$DelaySeconds)
  $lockPath = Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $Lab.StateDir 'leases.lock')
  $statePath = Assert-ConformancePath -ConformanceHome $Lab -Path (Get-CcStatePath $Lab)
  Start-ThreadJob -ArgumentList $lockPath, $statePath, $Id, $DelaySeconds -ScriptBlock {
    param($lockPath, $statePath, $id, $delay)
    Start-Sleep -Seconds $delay
    $held = $null
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    while ($null -eq $held -and [DateTime]::UtcNow -lt $deadline) {
      try { $held = [IO.FileStream]::new($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) }
      catch [IO.IOException] { Start-Sleep -Milliseconds 50 }
    }
    if ($null -eq $held) { return 'the lock was not taken within 20 seconds' }
    try {
      $utf8 = [Text.UTF8Encoding]::new($false)
      $doc = [IO.File]::ReadAllText($statePath, $utf8) | ConvertFrom-Json -AsHashtable -DateKind String
      $out = [System.Collections.Generic.List[object]]::new()
      $found = $false
      foreach ($r in @($doc['leases'])) {
        if ($r['id'] -cne $id) { $out.Add($r); continue }
        $found = $true
        $n = [ordered]@{}
        foreach ($k in @($r.Keys)) { if ($k -cne 'driver' -and $k -cne 'state') { $n[$k] = $r[$k] } elseif ($k -ceq 'state') { $n['state'] = 'ready' } }
        $n['expires_at'] = [DateTime]::UtcNow.AddSeconds(3600).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
        $n['ssh'] = [ordered]@{ host_alias = "agentspace-$($r['project'])-$($id.Substring(0, 8))"; user = 'ubuntu' }
        if ($r.ContainsKey('driver')) { $n['driver'] = $r['driver'] }
        $out.Add($n)
      }
      if (-not $found) { return 'the lease was not in the lease state file' }
      $doc['leases'] = @($out)
      $text = (ConvertTo-Json -InputObject $doc -Compress -Depth 20) + "`n"
      [IO.File]::WriteAllBytes($statePath, $utf8.GetBytes($text))
      return 'rewritten'
    } finally { $held.Dispose() }
  }
}

# ---- K1 -----------------------------------------------------------------------------------------------------------
foreach ($plat in $script:KrArm, $script:KrAmd) {
  $sub = @{ Platform = $plat; Type = $script:LpPlatform[$plat].Type['m'] }
  Use-PvLab -Name "K1 ($onReady, row 3; $starting; D153 F1, D156 T4): On $plat, with the project's record ready at the m type, no last_attempt_at and a last_success_at, and no other lease of the project, a create with --platform $plat --size m" -Body {
    param($lab)
    [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $sub.Platform -InstanceType $sub.Type -LastSuccessAt (Get-PvAgo 600))))
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $results = [ordered]@{}
    $before = Get-LpSnapshot $lab
    $start = Get-CcNowSecond
    $extra = @('--platform', $sub.Platform, '--size', 'm')
    $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra $extra -StandIn $standIn
    $end = Get-CcNowSecond
    $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:KrProject -Platform $sub.Platform
    foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
    $results['answers pending, exit 0, with no expires_at, ssh or reasons, records one pending lease and makes no lease folder or alias file (plant rr1-ready-unheld)'] = $p
    $what = $(if ($sub.Platform -ceq $script:KrArm) { 'exactly provision -Host <project>' } else { 'exactly provision -Host <project> -Platform <platform>' })
    $results["starts the stand-in once, with $what (plant rr1-ready-unheld)"] = Get-LpStartedOnceProblems -StandIn $standIn -Project $script:KrProject -Platform $sub.Platform
    $results['leaves the record ready with its instance_type, last_attempt_at set within the run and last_success_at removed, and every other byte of hosts.json as it was (plant rr1-ready-unheld)'] = Get-KrStartedRecordProblems -Lab $lab -Platform $sub.Platform -InstanceType $sub.Type -Start $start -End $end
    return $results
  }
}

# ---- K2 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "K2 ($onReady, row 3; D153 F1): With the project's record ready at the m type and a live ready lease of the project on linux/arm64," -Body {
  param($lab)
  [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $script:LpPlatform[$script:KrArm].Type['m'])))
  Set-LpLeases -Lab $lab -Records @((New-KrLease -State 'ready' -ExpiresAt (Get-LpTime 3540)))
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $before = Get-LpSnapshot $lab
  $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  $p = Get-LpReadyProblems -Lab $lab -Run $run -Project $script:KrProject -Platform $script:KrArm
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , @{ 'a second create with --platform linux/arm64 --size m answers ready at once, starts nothing and leaves the registry as it was (plant rr2-pending-when-held)' = $p }
}

# ---- K3 -----------------------------------------------------------------------------------------------------------
foreach ($arm in @(
    @{ Label = 'an expired ready lease of the project (its expires_at an hour past)'; Tag = '(plants rr1-ready-unheld, rr3-expired-holds)'
      Make = { New-KrLease -State 'ready' -CreatedAgo 7200 -ExpiresAt (Get-LpTime -3600) } }
    @{ Label = 'a released lease of the project, its expires_at still to come'; Tag = '(plant rr1-ready-unheld)'
      Make = { New-KrLease -State 'released' -CreatedAgo 600 -ExpiresAt (Get-LpTime 3000) -ReleasedAt (Get-LpTime -300) } }
    @{ Label = 'an unsatisfiable lease of the project'; Tag = '(plant rr1-ready-unheld)'
      Make = { New-KrLease -State 'unsatisfiable' } }
    @{ Label = 'a live ready lease of the project on linux/amd64'; Tag = '(plants rr1-ready-unheld, rr4-platform-holds)'
      Make = { New-KrLease -State 'ready' -Platform $script:KrAmd -ExpiresAt (Get-LpTime 3540) } }
    @{ Label = 'a live ready lease of another project'; Tag = '(plant rr1-ready-unheld)'
      Make = { New-KrLease -State 'ready' -Project 'krother' -ExpiresAt (Get-LpTime 3540) } })) {
  $sub = $arm
  Use-PvLab -Name "K3 ($onReady, row 3; D153 F1): With the project's linux/arm64 record ready at the m type and $($sub.Label), which does not hold the host," -Body {
    param($lab)
    $type = $script:LpPlatform[$script:KrArm].Type['m']
    [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $type)))
    Set-LpLeases -Lab $lab -Records @((& $sub.Make))
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $before = Get-LpSnapshot $lab
    $start = Get-CcNowSecond
    $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
    $end = Get-CcNowSecond
    $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:KrProject -Platform $script:KrArm
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
    foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:KrProject -Platform $script:KrArm)) { $p.Add($x) }
    foreach ($x in (Get-KrStartedRecordProblems -Lab $lab -Platform $script:KrArm -InstanceType $type -Start $start -End $end)) { $p.Add($x) }
    return , @{ "a create with --platform linux/arm64 --size m answers pending, leaves the other record as it was and starts the stand-in once with exactly provision -Host <project> $($sub.Tag)" = $p }
  }
}

# ---- K4 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "K4 ($starting, step 2, D77; D156 T4): With the project's record ready at the m type and no other lease, after a create whose start run places nothing (the stand-in makes no host)," -Body {
  param($lab)
  [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $script:LpPlatform[$script:KrArm].Type['m'])))
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $results = [ordered]@{}
  $made = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  $p = Get-PvPendingDocProblems -Run $made -Project $script:KrProject
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:KrProject -Platform $script:KrArm)) { $p.Add($x) }
  $results['the create answers pending and starts the stand-in once (plant rr1-ready-unheld)'] = $p
  $p = [System.Collections.Generic.List[string]]::new()
  if ($made.Json -isnot [hashtable] -or $made.Json['state'] -cne 'pending') { $p.Add('There is no pending lease to read') }
  else {
    $hash = Get-PvHostsHash $lab
    $get = Invoke-PvLease -Lab $lab -Arguments @('get', [string]$made.Json['id']) -StandIn $standIn
    foreach ($x in (Get-PvPendingDocProblems -Run $get -Project $script:KrProject)) { $p.Add("get: $x") }
    Start-Sleep -Seconds 3
    $n = @(Get-PvStartedLines $standIn).Count
    if ($n -ne 1) { $p.Add("The stand-in was started $n times in all, not once") }
    if ((Get-PvHostsHash $lab) -cne $hash) { $p.Add('get wrote hosts.json') }
  }
  $results['a get of the lease within 5 minutes still prints it pending, starts nothing more and leaves the registry as it was (plants rr1-ready-unheld, rr5-start-ignores-spacing)'] = $p
  return $results
}

# ---- K5 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "K5 ($getSec; D153 F2): With a stored pending lease on a ready host, no run due, and the case rewriting it as ready under the lease state lock 3 seconds after the get starts, with AGENTSPACE_WAIT_SECONDS $($script:KrLongBound)," -Body {
  param($lab)
  $lease = Initialize-KrPending -Lab $lab
  $id = [string]$lease['id']
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $job = Start-KrReadyRewrite -Lab $lab -Id $id -DelaySeconds 3
  $run = Invoke-PvLease -Lab $lab -Arguments @('get', $id, '--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:KrLongBound }
  $done = $null
  if (Wait-Job -Job $job -Timeout 30) { $done = @(Receive-Job -Job $job) | Select-Object -Last 1 }
  Remove-Job -Job $job -Force -ErrorAction SilentlyContinue
  $p = Get-ConformanceSuccessProblems -Run $run
  if ($done -cne 'rewritten') { $p.Add("Setup: the case's rewrite did not happen: $(if ($done) { $done } else { 'it did not end within 30 seconds' })") }
  if ($run.Json -is [hashtable]) {
    if ($run.Json['id'] -cne $id) { $p.Add('get --wait printed another lease') }
    if ($run.Json['state'] -cne 'ready') { $p.Add("get --wait printed the lease '$(ConvertTo-ConformanceMasked $run.Json['state'])', not ready") }
  }
  foreach ($x in (Get-KrSecondsProblems -Run $run -AtLeast 3 -Under 40 -What 'get --wait')) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , @{ 'get --wait prints the lease ready, exit 0, once it is ready, after the rewrite and well before the bound, and starts nothing (plant rr6-wait-ignored)' = $p }
}

# ---- K6 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "K6 ($getSec; D153 F2, D156 T6): With a stored pending lease on a ready host, no run due, and AGENTSPACE_WAIT_SECONDS $($script:KrShortBound)," -Body {
  param($lab)
  $lease = Initialize-KrPending -Lab $lab
  $id = [string]$lease['id']
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $hash = Get-PvHostsHash $lab
  $run = Invoke-PvLease -Lab $lab -Arguments @('get', $id, '--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:KrShortBound }
  $p = Get-PvPendingDocProblems -Run $run -Project $script:KrProject
  if ($run.Json -is [hashtable] -and $run.Json['id'] -cne $id) { $p.Add('get --wait printed another lease') }
  foreach ($x in (Get-KrSecondsProblems -Run $run -AtLeast $script:KrShortBound -Under 60 -What 'get --wait')) { $p.Add($x) }
  if ((Get-PvHostsHash $lab) -cne $hash) { $p.Add('get --wait wrote hosts.json, with no run due') }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , @{ 'get --wait prints the pending document, exit 0, after at least the bound and well under 1800 seconds, and starts nothing (plants rr6-wait-ignored, rr7-bound-ignored)' = $p }
}
Use-PvLab -Name "K6 ($createSec; D153 F1 and F2, D156 T6): With the project's record ready at the m type, no other lease of the project and AGENTSPACE_WAIT_SECONDS $($script:KrShortBound)," -Body {
  param($lab)
  [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $script:LpPlatform[$script:KrArm].Type['m'])))
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:KrShortBound }
  $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:KrProject -Platform $script:KrArm
  foreach ($x in (Get-KrSecondsProblems -Run $run -AtLeast $script:KrShortBound -Under 60 -What 'create --wait')) { $p.Add($x) }
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:KrProject -Platform $script:KrArm)) { $p.Add($x) }
  return , @{ 'create --wait prints the pending document, exit 0, after at least the bound and well under 1800 seconds, its polls starting no second run (plants rr6-wait-ignored, rr7-bound-ignored)' = $p }
}
Use-PvLab -Name "K6 ($createSec; D153 F2): With AGENTSPACE_WAIT_SECONDS $($script:KrLongBound), a create --wait that is not answered pending returns at once:" -Body {
  param($lab)
  [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $script:LpPlatform[$script:KrArm].Type['m'])))
  Set-LpLeases -Lab $lab -Records @((New-KrLease -State 'ready' -ExpiresAt (Get-LpTime 3540)))
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $results = [ordered]@{}
  $wait = @{ AGENTSPACE_WAIT_SECONDS = [string]$script:KrLongBound }
  $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars $wait
  $p = Get-LpReadyProblems -Lab $lab -Run $run -Project $script:KrProject -Platform $script:KrArm
  foreach ($x in (Get-KrSecondsProblems -Run $run -Under 20 -What 'create --wait')) { $p.Add($x) }
  $results['create --wait with a live ready lease of the project holding the host answers ready, exit 0, in under 20 seconds (plants rr2-pending-when-held, rr12-wait-full-bound)'] = $p
  $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--wait', '--size', 'xxl', '--platform', 'linux/arm64') -StandIn $standIn -EnvVars $wait
  $p = Get-PvUnsatisfiableDocProblems -Run $run -Project $script:KrProject -Codes @('unsupported_size')
  foreach ($x in (Get-KrSecondsProblems -Run $run -Under 20 -What 'create --wait')) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  $results['create --wait --size xxl answers unsatisfiable, exit 0, in under 20 seconds, and neither create starts the stand-in (plant rr12-wait-full-bound)'] = $p
  return $results
}

# ---- K7 -----------------------------------------------------------------------------------------------------------
# The usage errors need no CA, no host and no lease: nothing is read or made. The ID is one no lease has.
Use-PvLab -NoCa -Name "K7 ($usageSec; D156 T5):" -Body {
  param($lab)
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $id = '7c1e4a2b-9d3f-4b6a-8e5c-1f2a3b4c5d6e'
  $results = [ordered]@{}
  $docs = [System.Collections.Generic.List[string]]::new()
  foreach ($c in @(
      @{ Key = 'create --wait --wait is usage on field wait, exit 2 (plant rr8-wait-twice-ok)'; A = @('create', '--project', $script:KrProject, '--wait', '--wait'); Field = 'wait'; Keep = $true }
      @{ Key = 'create --wait --Wait, twice in any case, is usage on field wait, exit 2 (plant rr8-wait-twice-ok)'; A = @('create', '--project', $script:KrProject, '--wait', '--Wait'); Field = 'wait' }
      @{ Key = 'get <id> --wait --wait is usage on field wait, exit 2 (plant rr8-wait-twice-ok)'; A = @('get', $id, '--wait', '--wait'); Field = 'wait'; Keep = $true }
      @{ Key = 'create --wait=x is usage on field wait, exit 2 (plant rr9-wait-value-ok)'; A = @('create', '--project', $script:KrProject, '--wait=x'); Field = 'wait'; Keep = $true }
      @{ Key = 'create --wait= (an empty value) is usage on field wait, exit 2 (plant rr9-wait-value-ok)'; A = @('create', '--project', $script:KrProject, '--wait='); Field = 'wait' }
      @{ Key = 'get <id> --wait=x is usage on field wait, exit 2 (plant rr9-wait-value-ok)'; A = @('get', $id, '--wait=x'); Field = 'wait'; Keep = $true }
      @{ Key = 'renew <id> --wait is an unknown option, usage with no field, exit 2 (plant rr10-wait-other-cmds)'; A = @('renew', $id, '--wait'); Field = '' }
      @{ Key = 'release <id> --wait is an unknown option, usage with no field, exit 2 (plant rr10-wait-other-cmds)'; A = @('release', $id, '--wait'); Field = '' }
      @{ Key = 'list --wait is an unknown option, usage with no field, exit 2 (plant rr10-wait-other-cmds)'; A = @('list', '--wait'); Field = '' })) {
    $run = Invoke-PvLease -Lab $lab -Arguments $c.A -StandIn $standIn
    $results[$c.Key] = Get-ConformanceErrorProblems -Run $run -Code usage -Field $c.Field
    if ($c.Keep -and -not [string]::IsNullOrWhiteSpace([string]$run.Stderr)) { $docs.Add([string]$run.Stderr) }
  }
  # lease-api.md, "Changes in v1.05, within v3" (D156 T5): the field wait is in v3's error schema and in no earlier one.
  $p = [System.Collections.Generic.List[string]]::new()
  if ($docs.Count -ne 4) { $p.Add("$($docs.Count) of the 4 errors on field wait printed a document") }
  foreach ($d in $docs) {
    if (-not (Test-ConformanceSchema -Json $d.TrimEnd("`n") -Schema 'error.output.schema.json')) { $p.Add('An error on field wait does not validate against contract v3''s error.output.schema.json') }
    if (Test-ConformanceSchema -Json $d.TrimEnd("`n") -Schema 'v2/error.output.schema.json') { $p.Add('An error on field wait validates against v2/error.output.schema.json, which has no place for it') }
  }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  $results['each error on field wait validates against v3''s error schema and fails v2''s, and no line starts the stand-in (no plant: schemas are contract)'] = $p
  return $results
}

# ---- K8 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "K8 ($lockSec; D153 F2): With the case holding the lease state lock throughout, a stored pending lease on a ready host, no run due, and AGENTSPACE_WAIT_SECONDS $($script:KrShortBound)," -Body {
  param($lab)
  $lease = Initialize-KrPending -Lab $lab
  $id = [string]$lease['id']
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  [void](Open-PvLock -Lab $lab -Path (Join-Path $lab.StateDir 'leases.lock'))
  $run = Invoke-PvLease -Lab $lab -Arguments @('get', $id, '--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:KrShortBound }
  $p = Get-PvPendingDocProblems -Run $run -Project $script:KrProject
  if ($run.Json -is [hashtable] -and $run.Json['id'] -cne $id) { $p.Add('get --wait printed another lease') }
  # A wait that took the lock would wait 30 seconds for it at its first poll (state.md, "The lease state lock").
  foreach ($x in (Get-KrSecondsProblems -Run $run -AtLeast $script:KrShortBound -Under 25 -What 'get --wait')) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , @{ 'get --wait still prints the pending document at the bound, exit 0, in under 25 seconds, never waiting for the lock (plant rr11-wait-takes-lock)' = $p }
}
Use-PvLab -Name "K8 ($lockSec; D153 F2): With the case holding the lease state lock for 8 seconds, the project's record ready at the m type, no other lease of the project and AGENTSPACE_WAIT_SECONDS $($script:KrShortBound)," -Body {
  param($lab)
  [void](Set-KrHosts -Lab $lab -Records @((New-KrHost -Platform $script:KrArm -InstanceType $script:LpPlatform[$script:KrArm].Type['m'])))
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $stream = Open-PvLock -Lab $lab -Path (Join-Path $lab.StateDir 'leases.lock')
  $job = Start-PvLockRelease -Stream $stream -AfterSeconds 8
  $run = Invoke-LpCreate -Lab $lab -Project $script:KrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:KrShortBound }
  [void](Wait-Job -Job $job -Timeout 30)
  Remove-Job -Job $job -Force -ErrorAction SilentlyContinue
  $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:KrProject -Platform $script:KrArm
  # Its own create waits for the lock (8 seconds); the bound counts from the command's start, so it is past by then,
  # and the wait ends at its first read after the create, with no poll. The limit of 12 seconds is the lock's 8 and 4
  # for the create's own work and two process starts. A bound counted from the end of the create (rr13) reads the lease
  # under the bound there, and sleeps at least one poll of 5 seconds first, so it returns after 8 + 5 = 13 seconds at
  # the least: over the limit. A false failure of this limit on a loaded machine is fixed by a longer lock hold
  # (AfterSeconds, with AtLeast and Under raised by the same amount), never by a looser limit alone, which would let
  # rr13 pass (the architect's rule for #0429).
  foreach ($x in (Get-KrSecondsProblems -Run $run -AtLeast 8 -Under 12 -What 'create --wait')) { $p.Add($x) }
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:KrProject -Platform $script:KrArm)) { $p.Add($x) }
  return , @{ 'create --wait waits for the lock for its create, its bound counted from the command''s start, and prints the pending document, exit 0, in under 12 seconds (plant rr13-wait-from-create)' = $p }
}

Exit-ConformanceRun
