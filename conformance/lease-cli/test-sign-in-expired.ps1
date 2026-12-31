#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The lease CLI's sign-in check (E1.12-T01-S01, #0502; D187, D188), from docs/lease-api.md, "The sign-in check",
# "Exit codes and errors" and "Messages", and docs/driver.md, "check_sign_in" (D31). From v1.12 every `create`,
# `renew`, `touch` and `--wait` checks that the caller's AWS sign-in works, and fails at once with `sign_in_expired`,
# exit 1, writing nothing, when it has expired or is missing.
#
# - It drives the program that AGENTSPACE_CMD names, only through the harness, as a separate process, in a throwaway
#   home with a throwaway CA. Every case has a home of its own.
# - The AWS CLI is always a stand-in (harness.ps1, "The AWS stand-in"), named through AGENTSPACE_AWS_CMD, and a
#   provisioning run is always a stand-in (provision-standin.ps1). No case reaches AWS or makes a host.
# - A case seeds its leases with the harness's default stand-in, which answers a working sign-in, and names a stand-in
#   of its own only for the command under test, so the calls it counts are that command's.
# - A wait asks again only when 20 seconds or more have passed since its last check ended, so a case in which the
#   sign-in expires during a wait bounds it at 60 seconds (AGENTSPACE_WAIT_SECONDS) and takes about 25.
#
# Plants. Each case names the plant it fails on, or says why it has none:
# - pl18-no-check: the CLI never asks the driver to check the sign-in, at the start or during a wait.
# - pl19-check-late: `create`, `renew` and `touch` check the sign-in after their records are written, not before the
#   lock, and fail with the same message.
# - pl20-no-wait-check: a wait never checks again after its start.
# - pl21-all-expired: every outcome of the check but success is `expired`: any failed call, a program that cannot be
#   started and a call that did not end.
#
# The cases:
#   SI1 to SI11   An expired or missing sign-in: `sign_in_expired`, the pinned message, and nothing written.
#   SG1 to SG5    A sign-in that works: the command as without the check, and exactly one check, for the current region.
#   OF1 to OF8    A check that fails for any other reason or does not end lets the command go on.
#                 With no AWS program (OF7), the later machine read fails before placement (D261 G11).
#   OF9           The harness, not the check: a pwsh that a stand-in starts waits for no other PowerShell (#0635).
#   NC1 to NC6    The commands that make no check.
#   W1 to W7      A `--wait`: when it checks again, and what it does when the sign-in has expired by then.
#   AI1           The account ID the check's call answers is in no output and no file.
#
# From v1.15 (#0585; D210 Y4) a `create` whose lease is `ready` makes one call more, after the check: the one that names the lease's
# host. The stand-in answers it by itself, whatever it answers to the check, and records it, so a case whose create is `ready`
# counts it too (Get-SiCallProblems -Named). What the call holds, and what a create does when it fails, is
# test-host-name-tags.ps1's.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot '..\console-name-common.ps1')
Assert-ConformanceCanRun

$script:SiProject = 'conf'
$script:SiAccount = $script:ConformanceAwsAccountPieces -join ''

# --- Helpers -------------------------------------------------------------------------------------------------------

function New-SiProblems { return , [System.Collections.Generic.List[string]]::new() }

# Every file and folder of the home's .agentspace and .ssh, by relative path, each file by the SHA-256 of its bytes.
# The state folder and every lease's credential are under .agentspace; the aliases are under .ssh.
function Get-SiMap {
  param([Parameter(Mandatory)]$Lab)
  $map = @{}
  foreach ($base in '.agentspace', '.ssh') {
    $root = Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $Lab.UserProfile $base)
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { $map[$base] = 'absent'; continue }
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
function Get-SiMapProblems {
  param([Parameter(Mandatory)]$Before, [Parameter(Mandatory)]$After)
  $p = New-SiProblems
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

# The problems with the calls an AWS stand-in recorded: $Count of them, each the sign-in check's for $Region. With -Named the first
# command was a `create` that answered `ready`, so the call that names its host comes right after the first check, and no other. No
# case here has a project list, so the host has no number, and its record names no region, so the call goes to us-east-2.
function Get-SiCallProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][int]$Count, [string]$Region = 'us-east-2', [switch]$Named)
  $p = New-SiProblems
  $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $Lab -Name $Name
  if ($Named) {
    $naming = Get-CnCallLine -InstanceId $script:ConformanceInstanceId -Project $script:SiProject -Platform 'linux/arm64'
    if ($calls.Count -lt 2 -or $calls[1] -cne $naming) { $p.Add('The call after the first check is not the one that names the lease''s host') }
    $calls = @(for ($i = 0; $i -lt $calls.Count; $i++) { if ($i -ne 1) { $calls[$i] } })
  }
  if ($calls.Count -ne $Count) { $p.Add("The sign-in was checked $($calls.Count) time(s), not $Count") }
  $want = "sts get-caller-identity --region $Region --output json"
  $wrong = @($calls | Where-Object { $_ -cne $want })
  if ($wrong.Count -gt 0) { $p.Add("$($wrong.Count) call(s) are not '$want'") }
  return , $p
}

# The problems with a run that MUST have failed with sign_in_expired: exit 1, nothing on stdout, and on stderr exactly
# one compact error document, valid, holding `code` and `message` alone, the message the pinned one for $Place.
function Get-SiRefusalProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Place, [string]$LeaseId = '')
  $p = Get-ConformanceErrorProblems -Run $Run -Code 'sign_in_expired'
  if ($Run.TimedOut) { $p.Add('The command did not end within its limit') }
  $doc = $Run.ErrorJson
  if ($doc -is [hashtable]) {
    $members = (@($doc.Keys | ForEach-Object { [string]$_ } | Sort-Object) -join ', ')
    if ($members -cne 'code, message') { $p.Add("The error document's members are [$members], not code and message alone") }
    if ($doc['message'] -cne (Get-CcSignInMessage -Place $Place -LeaseId $LeaseId)) {
      $p.Add("The message is not the one the spec gives: '$(ConvertTo-ConformanceMasked ([string]$doc['message']))'")
    }
  }
  if (([string]$Run.Stdout + [string]$Run.Stderr).Contains($script:SiAccount)) { $p.Add('The output holds the account ID') }
  return , $p
}

# The problems with a run that MUST have gone on as it did before v1.12: exit 0, one valid lease document, an empty
# stderr, and the state given.
function Get-SiSuccessProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State)
  $p = Get-ConformanceSuccessProblems -Run $Run
  if ($Run.TimedOut) { $p.Add('The command did not end within its limit') }
  if ($Run.Json -is [hashtable] -and $Run.Json['state'] -cne $State) { $p.Add("The lease's state is '$($Run.Json['state'])', not $State") }
  if ($Run.ExitCode -ne 0 -and $Run.Stderr) { $p.Add("It said: $(ConvertTo-ConformanceMasked $Run.Stderr.Trim())") }
  return , $p
}

# A home with the project's host `ready` and no lease holding it, so a `create` answers `pending` and starts a run
# (driver.md, "On a ready host", row 3; D153 F1).
function Set-SiUnheldHost {
  param([Parameter(Mandatory)]$Lab)
  [void](Add-ConformanceReadyHost -ConformanceHome $Lab -Project $script:SiProject -NoHolder)
}

# A home with the project's host `ready` and held, so a `create` answers `ready`.
function Set-SiHeldHost {
  param([Parameter(Mandatory)]$Lab)
  [void](Add-ConformanceReadyHost -ConformanceHome $Lab -Project $script:SiProject)
}

# A `ready` lease made with the harness's default stand-in, or a throw, since no case below can go on without it.
function New-SiReadyLease {
  param([Parameter(Mandatory)]$Lab)
  $made = New-CcReadyLease -Lab $Lab -Project $script:SiProject
  if (-not $made.Ok) { throw "Setup: no ready lease was made: $(Format-CcRun $made.Run)" }
  return [string]$made.Doc['id']
}

# A `pending` lease made with the harness's default stand-in on a host nobody holds, whose run is the stand-in's.
function New-SiPendingLease {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$StandIn)
  Set-SiUnheldHost -Lab $Lab
  $run = Invoke-PvLease -Lab $Lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $StandIn
  $id = if ($run.Json -is [hashtable]) { [string]$run.Json['id'] } else { '' }
  if ($run.ExitCode -ne 0 -or $run.Json -isnot [hashtable] -or $run.Json['state'] -cne 'pending' -or $id -cnotmatch '\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z') {
    throw "Setup: no pending lease was made: $(Format-CcRun $run)"
  }
  return $id
}

# Runs a command whose sign-in check is the stand-in 'si' with the answer given, and returns the problems with its
# refusal: the pinned message, nothing written, one call, no provisioning run and no ssh.
function Get-SiRefusedAndUnwritten {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [Parameter(Mandatory)][string]$Place,
    [string]$Answer = 'session-expired', [Parameter(Mandatory)]$StandIn, [hashtable]$EnvVars = @{})
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'si' -Answer $Answer
  $e = @{ AGENTSPACE_AWS_CMD = $aws }
  foreach ($k in @($EnvVars.Keys)) { $e[$k] = $EnvVars[$k] }
  $before = Get-SiMap -Lab $Lab
  $ssh = (Get-ConformanceQuietSshCalls -ConformanceHome $Lab).Count
  $run = Invoke-PvLease -Lab $Lab -Arguments $Arguments -StandIn $StandIn -EnvVars $e
  $p = Get-SiRefusalProblems -Run $run -Place $Place
  foreach ($x in (Get-SiCallProblems -Lab $Lab -Name 'si' -Count 1)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $StandIn)) { $p.Add($x) }
  foreach ($x in (Get-SiMapProblems -Before $before -After (Get-SiMap -Lab $Lab))) { $p.Add($x) }
  if ((Get-ConformanceQuietSshCalls -ConformanceHome $Lab).Count -ne $ssh) { $p.Add('An ssh connection was made') }
  return , $p
}

# --- An expired or missing sign-in: nothing written ------------------------------------------------------------

$expired = 'lease-api.md#the-sign-in-check; D188 L2'

foreach ($arm in @(
    @{ Id = 'SI1'; What = 'A create whose session has expired, on a host nobody holds,'; Answer = 'session-expired'; Held = $false; Wait = $false }
    @{ Id = 'SI2'; What = 'A create whose session has expired, one that would answer ready,'; Answer = 'session-expired'; Held = $true; Wait = $false }
    @{ Id = 'SI3'; What = 'A create --wait whose session has expired before it starts'; Answer = 'session-expired'; Held = $false; Wait = $true }
    @{ Id = 'SI4'; What = 'A create with no credentials'; Answer = 'no-credentials'; Held = $false; Wait = $false }
    @{ Id = 'SI5'; What = 'A create whose security token is expired (ExpiredToken)'; Answer = 'token-expired'; Held = $false; Wait = $false })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($expired): $($sub.What) fails with sign_in_expired and the pinned message, exit 1, writes nothing and starts no run (plants pl18-no-check, pl19-check-late)" -Body {
    param($lab)
    if ($sub.Held) { Set-SiHeldHost -Lab $lab } else { Set-SiUnheldHost -Lab $lab }
    $run = New-PvStandIn -Lab $lab -Name 'run'
    $arguments = @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm')
    $extra = @{}
    if ($sub.Wait) { $arguments += '--wait'; $extra['AGENTSPACE_WAIT_SECONDS'] = '6' }
    return , (Get-SiRefusedAndUnwritten -Lab $lab -Arguments $arguments -Place 'create' -Answer $sub.Answer -StandIn $run -EnvVars $extra)
  }
}

foreach ($verb in @(@{ Id = 'SI6'; Verb = 'renew' }, @{ Id = 'SI7'; Verb = 'touch' })) {
  $sub = $verb
  Use-PvLab -Name "$($sub.Id) ($expired): A $($sub.Verb) of a ready lease whose session has expired fails with sign_in_expired and the pinned message, exit 1, writes nothing and makes no ssh connection (plants pl18-no-check, pl19-check-late)" -Body {
    param($lab)
    [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
    $id = New-SiReadyLease -Lab $lab
    # A second later, so that a renew or a touch that did write would change the record.
    Start-Sleep -Seconds 2
    $run = New-PvStandIn -Lab $lab -Name 'run'
    return , (Get-SiRefusedAndUnwritten -Lab $lab -Arguments @($sub.Verb, $id) -Place $sub.Verb -StandIn $run)
  }
}

Use-PvLab -Name "SI8 ($expired): A get --wait of a pending lease whose session has expired fails with sign_in_expired, says the lease is unchanged, and writes nothing (plant pl18-no-check)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'first'
  $id = New-SiPendingLease -Lab $lab -StandIn $run
  [void](Wait-PvStarted -StandIn $run -Count 1)
  [void](Wait-PvCalls -StandIn $run -Count 1 -TimeoutSeconds 40)
  $none = New-PvStandIn -Lab $lab -Name 'run'
  return , (Get-SiRefusedAndUnwritten -Lab $lab -Arguments @('get', $id, '--wait') -Place 'get-wait' -StandIn $none -EnvVars @{ AGENTSPACE_WAIT_SECONDS = '6' })
}

Use-PvLab -Name "SI9 ($expired): A get --wait of a ready lease whose session has expired fails with sign_in_expired, though its lease is not pending, and writes nothing (plant pl18-no-check)" -Body {
  param($lab)
  $id = New-SiReadyLease -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  return , (Get-SiRefusedAndUnwritten -Lab $lab -Arguments @('get', $id, '--wait') -Place 'get-wait' -StandIn $run)
}

Use-PvLab -Name "SI10 ($expired; lease-api.md#exit-codes-and-errors, the order): A renew of an ID no lease has, with an expired session, is sign_in_expired and not not_found, and writes nothing (plants pl18-no-check, pl19-check-late)" -Body {
  param($lab)
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
  [void](New-SiReadyLease -Lab $lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  return , (Get-SiRefusedAndUnwritten -Lab $lab -Arguments @('renew', '00000000-0000-4000-8000-000000000000') -Place 'renew' -StandIn $run)
}

Use-PvLab -Name "SI11 ($expired; D188 L2): With an expired session and a released lease," -Body {
  param($lab)
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
  $id = New-SiReadyLease -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $released = Invoke-PvLease -Lab $lab -Arguments @('release', $id) -StandIn $run
  if ($released.ExitCode -ne 0) { throw "Setup: the release failed: $(Format-CcRun $released)" }
  $results = [ordered]@{}
  foreach ($verb in 'renew', 'touch') {
    $none = New-PvStandIn -Lab $lab -Name "run-$verb"
    $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name "si-$verb" -Answer 'session-expired'
    $before = Get-SiMap -Lab $lab
    $r = Invoke-PvLease -Lab $lab -Arguments @($verb, $id) -StandIn $none -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
    $p = Get-SiRefusalProblems -Run $r -Place $verb
    foreach ($x in (Get-SiCallProblems -Lab $lab -Name "si-$verb" -Count 1)) { $p.Add($x) }
    foreach ($x in (Get-SiMapProblems -Before $before -After (Get-SiMap -Lab $lab))) { $p.Add($x) }
    $results["$verb is sign_in_expired and not invalid_state, and writes nothing (plants pl18-no-check, pl19-check-late)"] = $p
  }
  return $results
}

# --- A sign-in that works ----------------------------------------------------------------------------------------

$works = 'lease-api.md#the-sign-in-check; driver.md#check_sign_in'

Use-PvLab -Name "SG1 ($works): With a sign-in that works, a create prints its ready lease as before, after exactly one check, sts get-caller-identity for us-east-2, and the call that names its host (plants pl18-no-check, nt1-create-unnamed)" -Body {
  param($lab)
  Set-SiHeldHost -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si'
  $r = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-SiSuccessProblems -Run $r -State 'ready'
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 1 -Named)) { $p.Add($x) }
  return , $p
}

foreach ($verb in @(@{ Id = 'SG2'; Verb = 'renew' }, @{ Id = 'SG3'; Verb = 'touch' })) {
  $sub = $verb
  Use-PvLab -Name "$($sub.Id) ($works): With a sign-in that works, a $($sub.Verb) of a ready lease prints it as before, after exactly one call (plant pl18-no-check)" -Body {
    param($lab)
    [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
    $id = New-SiReadyLease -Lab $lab
    $run = New-PvStandIn -Lab $lab -Name 'run'
    $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si'
    $r = Invoke-PvLease -Lab $lab -Arguments @($sub.Verb, $id) -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
    $p = Get-SiSuccessProblems -Run $r -State 'ready'
    foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 1)) { $p.Add($x) }
    return , $p
  }
}

Use-PvLab -Name "SG4 ($works): With a sign-in that works, a get --wait of a ready lease prints byte for byte what a get without --wait prints, after exactly one call (plant pl18-no-check)" -Body {
  param($lab)
  $id = New-SiReadyLease -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si'
  $plain = Invoke-PvLease -Lab $lab -Arguments @('get', $id) -StandIn $run
  $r = Invoke-PvLease -Lab $lab -Arguments @('get', $id, '--wait') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-SiSuccessProblems -Run $r -State 'ready'
  if ($r.Stdout -cne $plain.Stdout) { $p.Add('Its document is not the one get prints without --wait') }
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 1)) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "SG5 ($works, the current region; state.md#the-regions-file): With a regions.json whose current region is us-east-1, a create asks us-east-1, and names its host in the host's own region, us-east-2 (plants pl18-no-check, nt1-create-unnamed)" -Body {
  param($lab)
  Set-SiHeldHost -Lab $lab
  Write-PvText -Lab $lab -Path (Join-Path $lab.UserProfile '.agentspace\regions.json') -Text "{`n  `"version`": 0,`n  `"current`": `"us-east-1`",`n  `"networks`": []`n}`n"
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si'
  $r = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = New-SiProblems
  if ($r.ExitCode -ne 0 -or $r.Stderr) { $p.Add("The create did not succeed in silence: $(Format-CcRun $r)") }
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 1 -Region 'us-east-1' -Named)) { $p.Add($x) }
  return , $p
}

# --- A check that fails for any other reason -------------------------------------------------------------------

$other = 'lease-api.md#the-sign-in-check, any other outcome; D187 F3'

# A file of the home, outside the stand-ins' folder, that holds $Text.
function Test-SiHomeHolds {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Text)
  foreach ($base in '.agentspace', '.ssh') {
    $root = Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $Lab.UserProfile $base)
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { continue }
    foreach ($file in @(Get-ChildItem -LiteralPath $root -Recurse -Force -File)) {
      try { $held = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($file.FullName)) }
      catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
      catch { throw 'A file of the home could not be read, so nothing shows what it holds' }
      if ($held.Contains($Text)) { return $true }
    }
  }
  return $false
}

foreach ($arm in @(
    @{ Id = 'OF1'; Answer = 'access-denied'; What = 'an AccessDenied answer'; Kept = 'AccessDenied' }
    @{ Id = 'OF2'; Answer = 'connection'; What = 'a connection that failed'; Kept = 'Could not connect' }
    @{ Id = 'OF3'; Answer = 'certificate'; What = 'a TLS certificate that has expired'; Kept = 'certificate has expired' }
    @{ Id = 'OF4'; Answer = 'certificate-upper'; What = 'the same in capital letters'; Kept = 'CERTIFICATE HAS EXPIRED' }
    @{ Id = 'OF5'; Answer = 'signature'; What = 'Signature expired'; Kept = 'Signature expired' }
    @{ Id = 'OF6'; Answer = 'signature-upper'; What = 'SIGNATURE EXPIRED in capital letters'; Kept = 'SIGNATURE EXPIRED' })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($other): A create whose check answers $($sub.What) goes on: exit 0, the ready lease, an empty stderr and the answer kept nowhere (plants pl18-no-check, pl21-all-expired, nt1-create-unnamed)" -Body {
    param($lab)
    Set-SiHeldHost -Lab $lab
    $run = New-PvStandIn -Lab $lab -Name 'run'
    $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si' -Answer $sub.Answer
    $r = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
    $p = Get-SiSuccessProblems -Run $r -State 'ready'
    foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 1 -Named)) { $p.Add($x) }
    if (Test-SiHomeHolds -Lab $lab -Text $sub.Kept) { $p.Add('A file of the home holds what the call answered') }
    return , $p
  }
}

Use-PvLab -Name "OF7 ($other, D188 L1 and D261 G11) A missing AWS program leaves the sign-in unknown and the held machine unreadable, exit 1, internal, no new lease (plant pl21-all-expired)" -Body {
  param($lab)
  Set-SiHeldHost -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $missing = Get-ConformanceMissingAws -ConformanceHome $lab
  $state = Assert-ConformancePath -ConformanceHome $lab -Path (Get-CcStatePath $lab)
  $before = [IO.File]::ReadAllText($state)
  $r = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $missing }
  $p = Get-ConformanceErrorProblems -Run $r -Code 'internal'
  if ($null -eq $r.ErrorJson -or $r.ErrorJson['message'] -cnotlike "*EC2 did not confirm the host's instance type and state*") {
    $p.Add('The error does not identify the unreadable machine')
  }
  if ([IO.File]::ReadAllText($state) -cne $before) { $p.Add('The lease file changed') }
  foreach ($x in (Get-PvNoStartProblems -StandIn $run)) { $p.Add($x) }
  return , $p
}

# The problem with the child a `hang` stand-in started: it MUST have been started, and MUST be gone, found by its
# process ID and its start time together, since an ID alone can be reused. A child still alive is stopped here, since
# this check started it. $null when none.
function Get-SiChildProblem {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Name)
  $file = Get-ConformanceAwsStandInChildPath -ConformanceHome $Lab -Name $Name
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return 'The stand-in never started its child process, so there was none to end' }
  $parts = ([IO.File]::ReadAllText($file)).Trim() -split ' '
  if ($parts.Count -ne 2 -or $parts[0] -cnotmatch '\A[0-9]+\z' -or $parts[1] -cnotmatch '\A[0-9]+\z') { return 'The child''s record is not a process ID and a start time' }
  $alive = $false
  try {
    $child = [Diagnostics.Process]::GetProcessById([int]$parts[0])
    $null = $child.Handle
    try { $alive = ($child.StartTime.ToFileTimeUtc() -eq [long]$parts[1]) } catch { $alive = $false }
    if ($alive) { try { $child.Kill($true) } catch { } }
  } catch { $alive = $false }
  if ($alive) { return 'The stand-in''s child process was still running after the command ended' }
  $null
}

Use-PvLab -Name "OF8 ($other; the 20-second bound): A create whose check does not end goes on after about 20 seconds: exit 0, the ready lease, an empty stderr, and the call's whole process tree ended (plants pl18-no-check, pl21-all-expired, nt1-create-unnamed)" -Body {
  param($lab)
  Set-SiHeldHost -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si' -Answer 'hang'
  $r = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-SiSuccessProblems -Run $r -State 'ready'
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 1 -Named)) { $p.Add($x) }
  if ($r.Seconds -lt 18 -or $r.Seconds -gt 60) { $p.Add("The command took $([int]$r.Seconds) seconds, not about 20") }
  $child = Get-SiChildProblem -Lab $lab -Name 'si'
  if ($child) { $p.Add($child) }
  return , $p
}

# What OF8 and W4 to W6 stand on: a pwsh that a stand-in starts in a home of its own runs at once, whatever another
# PowerShell of this Windows session does. PowerShell's telemetry would hold it at the mutex below until the mutex's
# owner ends, with the processor idle, which gives these cases' time-outs (#0635; conformance.md, The harness).
Use-PvLab -Name "OF9 (conformance.md, The harness; #0635): A pwsh started in a throwaway home runs at once while another process holds the mutex of PowerShell's telemetry (no plant: a check of the harness)" -Body {
  param($lab)
  $p = New-SiProblems
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $lab
  # Asked by itself, since the start below would also pass by a value of the caller's own.
  if ($childEnv['POWERSHELL_TELEMETRY_OPTOUT'] -cne '1') { $p.Add('The harness does not turn PowerShell''s telemetry off') }
  $mutex = $null
  $own = $false
  try {
    $mutex = [Threading.Mutex]::new($false, 'CreateUniqueUserId')
    # One that cannot be had is held by another process, which is the same thing to the start below.
    try { $own = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $own = $true }
    $pwshExe = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    $limit = 30
    $r = Start-ConformanceProcess -FilePath $pwshExe -Arguments @('-NoProfile', '-NonInteractive', '-Command', 'exit 7') -ChildEnvironment $childEnv -TimeoutSeconds $limit
    if ($r.TimedOut) { $p.Add("The pwsh had not ended after $limit seconds, while the mutex was held") }
    elseif ($r.ExitCode -ne 7) { $p.Add("The pwsh ended with exit $($r.ExitCode), not 7") }
  } finally {
    if ($own) { $mutex.ReleaseMutex() }
    if ($null -ne $mutex) { $mutex.Dispose() }
  }
  return , $p
}

# --- The commands that make no check -----------------------------------------------------------------------------

$never = 'lease-api.md#the-sign-in-check, which commands'
$control = 'no plant: a control, since no plant makes this command check'

# Runs command lines with an expired sign-in named, and returns the problems: each exits as given, and no call is made.
function Get-SiNoCheckProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][object[]]$Lines, [Parameter(Mandatory)]$StandIn)
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'si' -Answer 'session-expired'
  $p = New-SiProblems
  foreach ($line in $Lines) {
    $r = Invoke-PvLease -Lab $Lab -Arguments $line.Arguments -StandIn $StandIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
    $shown = 'lease ' + (($line.Arguments -join ' ') -replace '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}', '<id>')
    if ($line.Code) { foreach ($x in (Get-ConformanceErrorProblems -Run $r -Code $line.Code -Field $line.Field)) { $p.Add("'$shown': $x") } }
    elseif ($r.ExitCode -ne 0 -or $r.Stderr -or -not $r.Stdout) { $p.Add("'$shown' did not succeed in silence: $(Format-CcRun $r)") }
  }
  foreach ($x in (Get-SiCallProblems -Lab $Lab -Name 'si' -Count 0)) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "NC1 ($never; Command lines): A command line refused for its usage makes no check and fails as before, with an expired session ($control)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  return , (Get-SiNoCheckProblems -Lab $lab -StandIn $run -Lines @(
      @{ Arguments = @('create'); Code = 'usage'; Field = 'project' }
      @{ Arguments = @('renew'); Code = 'usage'; Field = 'id' }
      @{ Arguments = @('touch'); Code = 'usage'; Field = 'id' }
      @{ Arguments = @('get', '--wait'); Code = 'usage'; Field = 'id' }))
}

Use-PvLab -Name "NC2 ($never; values): A command refused for a value makes no check and fails as before, with an expired session ($control)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  return , (Get-SiNoCheckProblems -Lab $lab -StandIn $run -Lines @(
      @{ Arguments = @('create', '--project', 'Not A Project'); Code = 'invalid_value'; Field = 'project' }
      @{ Arguments = @('create', '--project', $script:SiProject, '--ttl', '48h'); Code = 'out_of_range'; Field = 'ttl' }
      @{ Arguments = @('renew', 'not-an-id'); Code = 'invalid_value'; Field = 'id' }
      @{ Arguments = @('get', 'not-an-id', '--wait'); Code = 'invalid_value'; Field = 'id' }))
}

Use-PvLab -Name "NC3 ($never): Every help of agentspace lease and its subcommands makes no check, with an expired session ($control)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $lines = @(@{ Arguments = @('--help'); Code = ''; Field = '' })
  foreach ($verb in 'create', 'get', 'renew', 'touch', 'release', 'list') { $lines += @{ Arguments = @($verb, '--help'); Code = ''; Field = '' } }
  return , (Get-SiNoCheckProblems -Lab $lab -StandIn $run -Lines $lines)
}

foreach ($arm in @(
    @{ Id = 'NC4'; Verb = 'get'; What = 'A get without --wait of a ready lease' }
    @{ Id = 'NC5'; Verb = 'list'; What = 'A list' }
    @{ Id = 'NC6'; Verb = 'release'; What = 'A release of a ready lease' })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($never; D188 L2): $($sub.What) makes no check and succeeds, with an expired session ($control)" -Body {
    param($lab)
    $id = New-SiReadyLease -Lab $lab
    $run = New-PvStandIn -Lab $lab -Name 'run'
    $arguments = if ($sub.Verb -ceq 'list') { @('list') } else { @($sub.Verb, $id) }
    return , (Get-SiNoCheckProblems -Lab $lab -StandIn $run -Lines @(@{ Arguments = $arguments; Code = ''; Field = '' }))
  }
}

# --- A wait ------------------------------------------------------------------------------------------------------

$wait = 'lease-api.md#the-sign-in-check, during a wait; D187 F4, D188 L3'

# The problems with how long a wait took whose second check found the sign-in expired: that check comes 20 to 25
# seconds after the first, and the wait ends at once, well before its bound of 60.
function Get-SiWaitTimeProblems {
  param([Parameter(Mandatory)]$Run)
  $p = New-SiProblems
  if ($Run.Seconds -lt 18 -or $Run.Seconds -gt 55) { $p.Add("The command took $([int]$Run.Seconds) seconds: its second check comes after 20, and it ends at once") }
  return , $p
}

# The text of a pwsh script a stand-in runs while the command waits, which changes the home's one pending lease as
# $Change says, with the record in $r, the lease state file read and written around it.
function Get-SiRewriteScript {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Change)
  $state = (Assert-ConformancePath -ConformanceHome $Lab -Path (Get-CcStatePath $Lab)).Replace("'", "''")
  return (@(
      "`$ErrorActionPreference = 'Stop'",
      "`$utf8 = [Text.UTF8Encoding]::new(`$false)",
      "`$doc = [IO.File]::ReadAllText('$state', `$utf8) | ConvertFrom-Json -AsHashtable -DateKind String",
      "foreach (`$r in @(`$doc['leases'])) {",
      "  if (`$r['state'] -cne 'pending') { continue }",
      $Change,
      '}',
      "[IO.File]::WriteAllBytes('$state', `$utf8.GetBytes((ConvertTo-Json -InputObject `$doc -Compress -Depth 20) + `"``n`"))") -join "`n")
}

$script:SiMakeReady = @'
  $r['state'] = 'ready'
  $r['expires_at'] = [DateTime]::UtcNow.AddSeconds(3600).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
  $r['ssh'] = [ordered]@{ host_alias = "agentspace-$($r['project'])-$($r['id'].Substring(0, 8))"; user = 'ubuntu' }
'@

$script:SiMakeUnsatisfiable = @'
  $r['state'] = 'unsatisfiable'
  $r['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No host can take this lease.' })
'@

# Runs `create --wait` on a host nobody holds, its sign-in working at the start and expired at the next check, with
# $BeforeAnswer run in between. Returns the run and, from the lease state file, the one lease's record.
function Invoke-SiExpiringCreate {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$StandIn, [string]$BeforeAnswer = '')
  Set-SiUnheldHost -Lab $Lab
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'si' -Answer 'session-expired' -WorksFirst 1 -BeforeAnswer $BeforeAnswer
  $r = Invoke-PvLease -Lab $Lab -Arguments @('create', '--project', $script:SiProject, '--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $StandIn `
    -EnvVars @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_WAIT_SECONDS = '60' }
  $state = Read-CcState $Lab
  $records = @(if ($state) { @($state['leases']) | Where-Object { $_['project'] -ceq $script:SiProject } })
  if ($records.Count -ne 1) { throw "Setup: the lease state file holds $($records.Count) leases of the project, not the one create --wait made: $(Format-CcRun $r)" }
  return [pscustomobject]@{ Run = $r; Record = $records[0] }
}

# The problems with a lease that create --wait MUST have released: the refusal that names it, its record `released`,
# no lease folder and no alias file.
function Get-SiReleasedProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Made)
  $id = [string]$Made.Record['id']
  $p = Get-SiRefusalProblems -Run $Made.Run -Place 'create-released' -LeaseId $id
  if ($Made.Record['state'] -cne 'released') { $p.Add("The lease's record is $($Made.Record['state']), not released") }
  if (-not $Made.Record.ContainsKey('released_at')) { $p.Add('The record has no released_at') }
  if (Test-Path -LiteralPath (Get-CcLeaseDir $Lab $id)) { $p.Add('The lease has a lease folder') }
  if (Test-Path -LiteralPath (Get-CcAliasPath $Lab "agentspace-$($script:SiProject)-$($id.Substring(0, 8))")) { $p.Add('The lease has an alias file') }
  foreach ($x in (Get-SiCallProblems -Lab $Lab -Name 'si' -Count 2)) { $p.Add($x) }
  foreach ($x in (Get-SiWaitTimeProblems -Run $Made.Run)) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "W1 ($wait): A create --wait whose sign-in expires while it waits releases the pending lease it made, fails with sign_in_expired naming it, and ends at once (plants pl18-no-check, pl20-no-wait-check)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $made = Invoke-SiExpiringCreate -Lab $lab -StandIn $run
  return , (Get-SiReleasedProblems -Lab $lab -Made $made)
}

Use-PvLab -Name "W2 ($wait): A get --wait whose sign-in expires while it waits fails with sign_in_expired, and the lease's record is byte for byte as it was (plants pl18-no-check, pl20-no-wait-check)" -Body {
  param($lab)
  $first = New-PvStandIn -Lab $lab -Name 'first'
  $id = New-SiPendingLease -Lab $lab -StandIn $first
  [void](Wait-PvStarted -StandIn $first -Count 1)
  [void](Wait-PvCalls -StandIn $first -Count 1 -TimeoutSeconds 40)
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si' -Answer 'session-expired' -WorksFirst 1
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $before = Get-SiMap -Lab $lab
  $r = Invoke-PvLease -Lab $lab -Arguments @('get', $id, '--wait') -StandIn $run -EnvVars @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_WAIT_SECONDS = '60' }
  $p = Get-SiRefusalProblems -Run $r -Place 'get-wait'
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 2)) { $p.Add($x) }
  foreach ($x in (Get-SiWaitTimeProblems -Run $r)) { $p.Add($x) }
  foreach ($x in (Get-SiMapProblems -Before $before -After (Get-SiMap -Lab $lab))) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "W3 ($wait; architect pin P5): A wait that ends within 20 seconds makes exactly one call, at its start," -Body {
  param($lab)
  $first = New-PvStandIn -Lab $lab -Name 'run'
  $id = New-SiPendingLease -Lab $lab -StandIn $first
  $results = [ordered]@{}
  foreach ($arm in @(@{ Name = 'get'; Arguments = @('get', $id, '--wait') }, @{ Name = 'create'; Arguments = @('create', '--project', $script:SiProject, '--wait', '--platform', 'linux/arm64', '--size', 'm') })) {
    $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name "si-$($arm.Name)"
    $r = Invoke-PvLease -Lab $lab -Arguments $arm.Arguments -StandIn $first -EnvVars @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_WAIT_SECONDS = '8' }
    $p = Get-SiSuccessProblems -Run $r -State 'pending'
    if ($r.Seconds -lt 8) { $p.Add("The command took $([int]$r.Seconds) seconds, less than its bound of 8") }
    foreach ($x in (Get-SiCallProblems -Lab $lab -Name "si-$($arm.Name)" -Count 1)) { $p.Add($x) }
    $results["in $($arm.Name) --wait, though it polls more than once (plant pl18-no-check)"] = $p
  }
  return $results
}

Use-PvLab -Name "W4 ($wait; architect pin P6): A create --wait whose lease has become ready when its sign-in is found expired releases it all the same, with the same failure (plants pl18-no-check, pl20-no-wait-check)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $made = Invoke-SiExpiringCreate -Lab $lab -StandIn $run -BeforeAnswer (Get-SiRewriteScript -Lab $lab -Change $script:SiMakeReady)
  # The record shows that it was made ready before the release: only a ready lease has an expires_at to keep.
  $p = Get-SiReleasedProblems -Lab $lab -Made $made
  if (-not $made.Record.ContainsKey('expires_at')) { $p.Add('Setup: the lease was never made ready, so this shows nothing of a ready one') }
  return , $p
}

Use-PvLab -Name "W5 ($wait; architect pin P6): A create --wait whose lease has become unsatisfiable when its sign-in is found expired has nothing to release, and prints it, exit 0, with an empty stderr (plants pl18-no-check, pl20-no-wait-check)" -Body {
  param($lab)
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $made = Invoke-SiExpiringCreate -Lab $lab -StandIn $run -BeforeAnswer (Get-SiRewriteScript -Lab $lab -Change $script:SiMakeUnsatisfiable)
  $p = Get-SiSuccessProblems -Run $made.Run -State 'unsatisfiable'
  if ($made.Record['state'] -cne 'unsatisfiable') { $p.Add("The lease's record is $($made.Record['state']), not unsatisfiable") }
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 2)) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "W6 ($wait, the message of a release that fails): A create --wait that cannot release its lease says so, names the command that does, and leaves the record not released (plants pl18-no-check, pl20-no-wait-check)" -Body {
  param($lab)
  # A file with no owner mark at the lease's alias path, which release's check step refuses (state.md, "Release, and
  # what it leaves"), written while the command waits, once the lease ID is in the lease state file.
  $aliasDir = (Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $lab.SshDir 'agentspace.d')).Replace("'", "''")
  $plant = @"
  New-Item -ItemType Directory -Force -Path '$aliasDir' | Out-Null
  [IO.File]::WriteAllText((Join-Path '$aliasDir' "agentspace-`$(`$r['project'])-`$(`$r['id'].Substring(0, 8))"), "# Not a lease's file``n")
"@
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $made = Invoke-SiExpiringCreate -Lab $lab -StandIn $run -BeforeAnswer (Get-SiRewriteScript -Lab $lab -Change $plant)
  $id = [string]$made.Record['id']
  $p = Get-SiRefusalProblems -Run $made.Run -Place 'create-not-released' -LeaseId $id
  if ($made.Record['state'] -ceq 'released') { $p.Add('The record is released, though the release was to fail') }
  $alias = Get-CcAliasPath $lab "agentspace-$($script:SiProject)-$($id.Substring(0, 8))"
  if (-not (Test-Path -LiteralPath $alias -PathType Leaf) -or [IO.File]::ReadAllText($alias) -cne "# Not a lease's file`n") { $p.Add('The file that was not the lease''s is gone or changed') }
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 2)) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "W7 ($wait; D187 F3): A wait whose second check fails for another reason goes on to its bound and prints the pending lease, exit 0, with an empty stderr (plants pl18-no-check, pl20-no-wait-check, pl21-all-expired)" -Body {
  param($lab)
  $first = New-PvStandIn -Lab $lab -Name 'run'
  $id = New-SiPendingLease -Lab $lab -StandIn $first
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si' -Answer 'connection' -WorksFirst 1
  $r = Invoke-PvLease -Lab $lab -Arguments @('get', $id, '--wait') -StandIn $first -EnvVars @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_WAIT_SECONDS = '32' }
  $p = Get-SiSuccessProblems -Run $r -State 'pending'
  if ($r.Seconds -lt 32) { $p.Add("The command took $([int]$r.Seconds) seconds, less than its bound of 32") }
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 2)) { $p.Add($x) }
  return , $p
}

# --- The account ID ---------------------------------------------------------------------------------------------

Use-PvLab -Name "AI1 (lease-api.md#the-sign-in-check, what the call answers; D5): The account ID the check's call answers is in no output of create, renew, touch or get --wait, and in no file of the home (plants pl18-no-check, nt1-create-unnamed; only its setup, that the four commands made their calls, fails there, since no plant prints or keeps the answer)" -Body {
  param($lab)
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
  Set-SiHeldHost -Lab $lab
  $run = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'si'
  $e = @{ AGENTSPACE_AWS_CMD = $aws }
  $p = New-SiProblems
  $made = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:SiProject, '--platform', 'linux/arm64', '--size', 'm') -StandIn $run -EnvVars $e
  if ($made.ExitCode -ne 0 -or $made.Json -isnot [hashtable] -or -not (Test-CcSuccess $made)) { $p.Add("Setup: the create failed: $(Format-CcRun $made)"); return , $p }
  $id = [string]$made.Json['id']
  $runs = @($made)
  foreach ($line in @(@('renew', $id), @('touch', $id), @('get', $id, '--wait'))) { $runs += Invoke-PvLease -Lab $lab -Arguments $line -StandIn $run -EnvVars $e }
  foreach ($x in (Get-SiCallProblems -Lab $lab -Name 'si' -Count 4 -Named)) { $p.Add("Setup: $x") }
  foreach ($r in $runs) { if (([string]$r.Stdout + [string]$r.Stderr).Contains($script:SiAccount)) { $p.Add('An output holds the account ID') } }
  $root = Assert-ConformancePath -ConformanceHome $lab -Path $lab.Root
  $holds = 0
  foreach ($file in @(Get-ChildItem -LiteralPath $root -Recurse -Force -File)) {
    if (Test-ConformanceHomeLockFile -Path $file.FullName) { continue }
    try { $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($file.FullName)) }
    catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
    catch { throw 'A file of the home could not be read, so nothing shows what it holds' }
    if ($text.Contains($script:SiAccount)) { $holds++ }
  }
  if ($holds -gt 0) { $p.Add("$holds file(s) of the home hold the account ID") }
  return , $p
}

Exit-ConformanceRun
