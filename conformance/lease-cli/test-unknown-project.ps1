#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The lease CLI's project check (E1.13-T01-S07, #0515; D191 U1 to U4), from docs/lease-api.md, "The project check",
# "Exit codes and errors", "Fields" and "Messages", and docs/driver.md, "check_project" (D31). From v1.13 a `create`
# for a project agentspace does not know fails at once with `unknown_project`, exit 3, and leaves nothing behind. A
# project is known when projects.json names it or hosts.json holds a record of it on the lease's platform.
#
# - It drives the program that AGENTSPACE_CMD names, only through the harness, as a separate process, in a throwaway
#   home with a throwaway CA. Every case has a home of its own.
# - The AWS CLI is always a stand-in (harness.ps1, "The AWS stand-in"), named through AGENTSPACE_AWS_CMD, and a
#   provisioning run is always a stand-in (provision-standin.ps1). No case reaches AWS or makes a host.
# - A case that expects the refusal expects, together: exit 3, nothing on stdout, the one error document byte for byte
#   and valid against schemas/error.output.schema.json, every file under the home's .agentspace and .ssh as it was (so
#   leases.json is byte for byte as seeded, or is not made), no provisioning run and no call of the AWS CLI.
#
# Plants. Each case names the plants it fails on, or says why it has none:
# - up1-no-check: the CLI never asks the driver whether it knows the project; place's own answer is left.
# - up2-old-answer: up1, and place answers `unsatisfiable` with `no_capacity` for a project the list does not name.
# - up3-check-after-sign-in: the CLI asks after it has checked the sign-in.
# - up4-list-alone: the host registry is not read, so an unlisted project that has a host is unknown.
# - up5-any-platform: a host record on any platform counts as the lease's host.
# - up6-unsure-is-unknown: a file that cannot be read answers that the project is unknown.
# - up7-approved-not-listed: the lease's platform must be approved for the project to be known.
# - up8-no-field: the error carries no `field`.
# - up9-check-under-lock: the CLI asks after it has checked the sign-in, taken the lock and read the records.
#
# The cases:
#   UK1 to UK9   A project agentspace does not know: `unknown_project`, and nothing recorded, written or called.
#   KP1 to KP3   A project that is listed, or has a host on the lease's platform: served as before.
#   KP4          A listed project whose platform is not approved: `unsatisfiable` with `no_capacity`, as before.
#   KP5 to KP7   A file that cannot be read: never `unknown_project`.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot '..\console-name-common.ps1')
Assert-ConformanceCanRun

$script:UkProject = 'conf'

# --- Helpers -------------------------------------------------------------------------------------------------------

function New-UkProblems { return , [System.Collections.Generic.List[string]]::new() }

# Every file and folder of the home's .agentspace and .ssh, by relative path, each file by the SHA-256 of its bytes.
# The state folder, the registry, the project list and every lock file are under .agentspace; the aliases are under .ssh.
function Get-UkMap {
  param([Parameter(Mandatory)]$Lab)
  $map = @{}
  foreach ($base in '.agentspace', '.ssh') {
    $root = Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $Lab.UserProfile $base)
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { $map[$base] = 'absent'; continue }
    $map[$base] = 'folder'
    foreach ($item in @(Get-ChildItem -LiteralPath $root -Recurse -Force)) {
      $rel = $base + $item.FullName.Substring($root.Length)
      if ($item.PSIsContainer) { $map[$rel] = 'folder'; continue }
      try { $map[$rel] = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes($item.FullName))) }
      catch { $map[$rel] = 'unreadable' }
    }
  }
  return $map
}

# The problems with a map taken after a command that MUST have written nothing.
function Get-UkMapProblems {
  param([Parameter(Mandatory)]$Before, [Parameter(Mandatory)]$After)
  $p = New-UkProblems
  $changed = @(
    @($After.Keys | Where-Object { -not $Before.ContainsKey($_) } | ForEach-Object { "added $_" })
    @($Before.Keys | Where-Object { -not $After.ContainsKey($_) } | ForEach-Object { "removed $_" })
    @($Before.Keys | Where-Object { $After.ContainsKey($_) -and $After[$_] -cne $Before[$_] } | ForEach-Object { "changed $_" }))
  if ($changed.Count -gt 0) {
    $shown = ($changed | Select-Object -First 4 | ForEach-Object { $_ -replace '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}', '<id>' -replace '-[0-9a-f]{8}\b', '-<8>' }) -join ', '
    $p.Add("The command wrote: $($changed.Count) change(s), such as $shown")
  }
  return , $p
}

# The problems with the number of calls the AWS stand-in 'uk' recorded.
function Get-UkCallProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][int]$Count)
  $p = New-UkProblems
  $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $Lab -Name 'uk'
  if ($calls.Count -ne $Count) { $p.Add("The AWS CLI was called $($calls.Count) time(s), not $Count") }
  return , $p
}

# Runs `agentspace lease <arguments>` with a new AWS stand-in 'uk' that gives $Answer, and a new provisioning stand-in.
# Returns the run, with what it found before it and the two stand-ins.
function Invoke-UkCommand {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [string]$Answer = 'works', [hashtable]$EnvVars = @{})
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'uk' -Answer $Answer
  $standIn = New-PvStandIn -Lab $Lab -Name 'run'
  $e = @{ AGENTSPACE_AWS_CMD = $aws }
  foreach ($k in @($EnvVars.Keys)) { $e[$k] = $EnvVars[$k] }
  $before = Get-UkMap -Lab $Lab
  $run = Invoke-PvLease -Lab $Lab -Arguments $Arguments -StandIn $standIn -EnvVars $e
  return [pscustomobject]@{ Run = $run; Before = $before; StandIn = $standIn }
}

# Runs a command that MUST be refused as `unknown_project` for $Project, and returns every problem with the refusal.
function Get-UkRefusalProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [string]$Project = $script:UkProject,
    [string]$Answer = 'works', [hashtable]$EnvVars = @{})
  $made = Invoke-UkCommand -Lab $Lab -Arguments $Arguments -Answer $Answer -EnvVars $EnvVars
  $p = Get-ConformanceUnknownProjectProblems -Run $made.Run -Project $Project
  if ($made.Run.TimedOut) { $p.Add('The command did not end within its limit') }
  foreach ($x in (Get-UkCallProblems -Lab $Lab -Count 0)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
  foreach ($x in (Get-UkMapProblems -Before $made.Before -After (Get-UkMap -Lab $Lab))) { $p.Add($x) }
  return , $p
}

# A plan of one turn in a file outside .agentspace and .ssh, whose stories hold $Subagents subagents each, with no `after`,
# so all of them work at once beside one dev lead. Returns the file's path.
function Write-UkPlan {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][int[]]$Subagents)
  $stories = for ($s = 0; $s -lt $Subagents.Count; $s++) {
    $subs = for ($a = 1; $a -le $Subagents[$s]; $a++) { '{"name":"A' + $a + '","model":"Opus","effort":"high"}' }
    '{"name":"S' + ($s + 1) + '","subagents":[' + (@($subs) -join ',') + ']}'
  }
  $path = Join-Path $Lab.Root 'uk-plan.json'
  Write-PvText -Lab $Lab -Path $path -Text ('{"name":"uk-plan","turns":[{"name":"T1","stories":[' + (@($stories) -join ',') + ']}]}')
  return $path
}

# The lease state file with one released lease of another project, so that a case has bytes to keep.
function Set-UkSeededRecord {
  param([Parameter(Mandatory)]$Lab)
  Set-LpLeases -Lab $Lab -Records @((New-LpLeaseRecord -State 'released' -Project 'otherproj' -CreatedAgo 600 -ReleasedAt (Get-LpTime -300)))
}

# --- A project agentspace does not know -----------------------------------------------------------------------

$check = 'lease-api.md#the-project-check; D191 U1'
$every = 'plants up1-no-check, up2-old-answer, up3-check-after-sign-in, up8-no-field, up9-check-under-lock'

Use-PvLab -Name "UK1 ($check): A create for a project with no record, and no project list at all, fails with unknown_project, and no lease state file is made ($every)" -Body {
  param($lab)
  $p = Get-UkRefusalProblems -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm')
  if (Test-Path -LiteralPath (Get-CcStatePath $lab)) { $p.Add('A lease state file was made') }
  return , $p
}

Use-PvLab -Name "UK2 ($check): A create for a project that a list of others does not name, given in capitals, fails with unknown_project naming it normalized, and the lease state file keeps its bytes ($every)" -Body {
  param($lab)
  Set-PvProjects -Lab $lab -Names @('otherproj', 'conf-2')
  Set-UkSeededRecord -Lab $lab
  return , (Get-UkRefusalProblems -Lab $lab -Arguments @('create', '--project', $script:UkProject.ToUpperInvariant(), '--platform', 'linux/arm64', '--size', 'm'))
}

Use-PvLab -Name "UK3 ($check): A create --wait for an unknown project fails with unknown_project and does not wait ($every)" -Body {
  param($lab)
  $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--wait', '--platform', 'linux/arm64', '--size', 'm') -EnvVars @{ AGENTSPACE_WAIT_SECONDS = '60' }
  $p = Get-ConformanceUnknownProjectProblems -Run $made.Run -Project $script:UkProject
  if ($made.Run.Seconds -ge 30) { $p.Add("The command took $([int]$made.Run.Seconds) seconds, not under 30, with a wait bounded at 60") }
  foreach ($x in (Get-UkCallProblems -Lab $lab -Count 0)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
  foreach ($x in (Get-UkMapProblems -Before $made.Before -After (Get-UkMap -Lab $lab))) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "UK4 ($check; before the sign-in check, pin N3): A create for an unknown project with an expired session still fails with unknown_project, and the AWS CLI is not called ($every)" -Body {
  param($lab)
  Set-UkSeededRecord -Lab $lab
  return , (Get-UkRefusalProblems -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm') -Answer 'session-expired')
}

foreach ($arm in @(
    @{ Id = 'UK5'; What = 'with a plan that a size holds'; Subagents = @(2) }
    @{ Id = 'UK6'; What = 'with a plan of 33 agents at once, which no size holds,'; Subagents = @(16, 16) })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($check; before the plan's size, pin N3): A create for an unknown project $($sub.What) fails with unknown_project ($every)" -Body {
    param($lab)
    $plan = Write-UkPlan -Lab $lab -Subagents $sub.Subagents
    return , (Get-UkRefusalProblems -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--plan', $plan, '--platform', 'linux/arm64'))
  }
}

foreach ($arm in @(
    @{ Id = 'UK7a'; What = 'an unsupported platform'; Extra = @('--platform', 'windows/arm64') }
    @{ Id = 'UK7b'; What = 'an unsupported profile'; Extra = @('--profile', 'agent-linux@1') }
    @{ Id = 'UK7c'; What = 'an unsupported size'; Extra = @('--size', 'xxl') })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($check; before what the driver supports, pin N3): A create for an unknown project with $($sub.What) fails with unknown_project, with no reason listed ($every)" -Body {
    param($lab)
    return , (Get-UkRefusalProblems -Lab $lab -Arguments (Add-ConformanceNamed -Line (@('create', '--project', $script:UkProject) + $sub.Extra)))
  }
}

Use-PvLab -Name "UK8 ($check; a host on another platform is not the lease's): A create on linux/arm64 for an unlisted project whose one host is on linux/amd64 fails with unknown_project ($every, up5-any-platform)" -Body {
  param($lab)
  [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project $script:UkProject -Platform 'linux/amd64' -InstanceType $script:LpPlatform['linux/amd64'].Type['m'])))
  return , (Get-UkRefusalProblems -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm'))
}

Use-PvLab -Name "UK9 ($check; before the lease state lock, pin N4): While the case holds the lease state lock, a create for an unknown project fails with unknown_project at once, never after the 30-second wait ($every)" -Body {
  param($lab)
  Set-UkSeededRecord -Lab $lab
  $held = Open-PvLock -Lab $lab -Path (Join-Path $lab.StateDir 'leases.lock')
  # The lock is let go whatever happens, since a file held open keeps the home from being removed.
  try {
    $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm')
    $p = Get-ConformanceUnknownProjectProblems -Run $made.Run -Project $script:UkProject
    if ($made.Run.Seconds -ge 25) { $p.Add("The command took $([int]$made.Run.Seconds) seconds, not under 25, beside a lock that is waited for 30") }
    foreach ($x in (Get-UkCallProblems -Lab $lab -Count 0)) { $p.Add($x) }
    foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
    # The map is taken while the lock is still held, as it was for the one before the command.
    foreach ($x in (Get-UkMapProblems -Before $made.Before -After (Get-UkMap -Lab $lab))) { $p.Add($x) }
  } finally { $held.Dispose() }
  return , $p
}

# --- A project that is known -----------------------------------------------------------------------------------

$stays = 'lease-api.md#the-project-check; D191 U3'

Use-PvLab -Name "KP1 ($stays): A create for a listed project with no host answers pending and starts one provisioning run, as before (no plant: every plant leaves a listed and approved project known)" -Body {
  param($lab)
  Set-PvProjects -Lab $lab -Names @($script:UkProject)
  $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm')
  $p = Get-PvPendingDocProblems -Run $made.Run -Project $script:UkProject
  foreach ($x in (Get-UkCallProblems -Lab $lab -Count 1)) { $p.Add($x) }
  foreach ($x in (Get-PvStartedOnceProblems -StandIn $made.StandIn -Project $script:UkProject)) { $p.Add($x) }
  return , $p
}

foreach ($arm in @(
    @{ Id = 'KP2'; What = 'and no project list'; List = $null; Plants = 'plant up4-list-alone' }
    @{ Id = 'KP3'; What = 'beside a project list that is not valid'; List = '{not json'; Plants = 'no plant of the check: the registry is read first, so this project''s list is never opened by it' })) {
  $sub = $arm
  $answer = if ($sub.List) { 'fails the limits check after sign-in' } else { 'gets a ready lease after sign-in and naming' }
  Use-PvLab -Name "$($sub.Id) ($stays): A create for an unlisted project with a ready host, $($sub.What), $answer ($($sub.Plants))" -Body {
    param($lab)
    [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project $script:UkProject)
    if ($null -ne $sub.List) { Write-PvText -Lab $lab -Path (Get-PvProjectsPath $lab) -Text $sub.List }
    $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm')
    if ($sub.List) {
      $p = Get-PvInternalProblems -Run $made.Run
      foreach ($x in (Get-UkCallProblems -Lab $lab -Count 1)) { $p.Add($x) }
      foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
      return , $p
    }
    $p = Get-ConformanceSuccessProblems -Run $made.Run
    if ($made.Run.Json -isnot [hashtable] -or $made.Run.Json['state'] -cne 'ready') { $p.Add("The create printed no ready lease: $(Format-CcRun $made.Run)") }
    # The second call names the lease's host (#0585; D210 Y4), which has no number, since no list that can be read has the project.
    foreach ($x in (Get-UkCallProblems -Lab $lab -Count 2)) { $p.Add($x) }
    $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $lab -Name 'uk'
    $naming = Get-CnCallLine -InstanceId $script:ConformanceInstanceId -Project $script:UkProject -Platform 'linux/arm64'
    if ($calls.Count -ne 2 -or $calls[1] -cne $naming) { $p.Add('The second call is not the one that names the lease''s host') }
    foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
    return , $p
  }
}

Use-PvLab -Name "KP4 ($stays): A create for a project listed for linux/amd64 alone, with no host, answers unsatisfiable with the one reason no_capacity and its message byte for byte (plant up7-approved-not-listed)" -Body {
  param($lab)
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name $script:UkProject
  $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm')
  $p = Get-PvUnsatisfiableDocProblems -Run $made.Run -Project $script:UkProject -Codes @('no_capacity')
  $reasons = @(if ($made.Run.Json -is [hashtable] -and $made.Run.Json.ContainsKey('reasons')) { $made.Run.Json['reasons'] })
  $want = Get-LpNotApprovedMessage -Project $script:UkProject -Platform 'linux/arm64'
  if ($reasons.Count -ne 1 -or [string]$reasons[0]['message'] -cne $want) { $p.Add('The one message is not the not-approved message, byte for byte') }
  foreach ($x in (Get-UkCallProblems -Lab $lab -Count 1)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
  return , $p
}

# --- A file that cannot be read --------------------------------------------------------------------------------

$unsure = 'driver.md#check_project; pin N1'

foreach ($arm in @(
    @{ Id = 'KP5'; File = 'projects.json'; Plants = 'plant up6-unsure-is-unknown' }
    @{ Id = 'KP7'; File = 'hosts.json'; Plants = 'plants up4-list-alone, up6-unsure-is-unknown' })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($unsure): With a $($sub.File) that is not valid and no host for the project, a create fails with internal, not unknown_project, and records nothing ($($sub.Plants))" -Body {
    param($lab)
    $path = if ($sub.File -ceq 'hosts.json') { Get-PvHostsPath $lab } else { Get-PvProjectsPath $lab }
    Write-PvText -Lab $lab -Path $path -Text '{not json'
    $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm')
    $p = Get-ConformanceErrorProblems -Run $made.Run -Code 'internal'
    foreach ($x in (Get-PvNothingRecordedProblems -Lab $lab)) { $p.Add($x) }
    foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
    return , $p
  }
}

Use-PvLab -Name "KP6 ($unsure; lease-api.md#the-sign-in-check): With a projects.json that is not valid, no host and an expired session, a create fails with sign_in_expired and writes nothing (plant up6-unsure-is-unknown)" -Body {
  param($lab)
  Write-PvText -Lab $lab -Path (Get-PvProjectsPath $lab) -Text '{not json'
  $made = Invoke-UkCommand -Lab $lab -Arguments @('create', '--project', $script:UkProject, '--platform', 'linux/arm64', '--size', 'm') -Answer 'session-expired'
  $p = Get-ConformanceErrorProblems -Run $made.Run -Code 'sign_in_expired'
  if ($made.Run.ErrorJson -is [hashtable] -and $made.Run.ErrorJson['message'] -cne (Get-CcSignInMessage -Place 'create')) { $p.Add('The message is not the sign-in message of create, byte for byte') }
  foreach ($x in (Get-UkCallProblems -Lab $lab -Count 1)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $made.StandIn)) { $p.Add($x) }
  foreach ($x in (Get-UkMapProblems -Before $made.Before -After (Get-UkMap -Lab $lab))) { $p.Add($x) }
  return , $p
}

Exit-ConformanceRun
