#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# EXPECTED TO FAIL against the installed v1.4 programs, whose `release` asks no stop. A v1.23 build MUST pass every
# result line.
#
# A conformance check under D34: it drives the lease CLI only as a separate process, through what docs/lease-api.md,
# docs/driver.md and docs/state.md document, with v0.07's recording stand-in for the program the CLI starts (a program
# outside agentspace; AGENTSPACE_PROVISION_CMD names it, as it names the provisioning run's, which is the one operator
# program the CLI starts). See docs/conformance.md. Cases of E1.05-T02-S01 (card #0430): the last release stops the
# host at once, each named by its row in docs/driver.md, "Conformance cases for v1.05's stop" (D153 F3; D158 U1 to
# U3, U5 and U6). Their IDs are J1 and on, a letter no other section uses for a case; J8 and on are the operator's,
# conformance/operator/test-unmet-host-down-unleased.ps1:
#   J1   The release of the project's last live lease on its platform, with the host's record `ready`, starts the
#        stand-in once with exactly `down -Host <project> [-Platform <os/arch>] -Unleased -Quiet` (`-Platform` off
#        linux/arm64 only), answers `released` as it always did, adds one line to release.log after the walks' line,
#        `lease=<id> stop asked project=<project> platform=<os/arch>`, and leaves hosts.json as it was. On
#        linux/arm64 and on linux/amd64. For a second host on linux/arm64, J1 also checks the host argument,
#        explicit platform and host= field while another lease keeps the original host up (D259 H10).
#   J2   With another live lease of the project on the platform, `ready` or `pending`, the release starts nothing and
#        logs no stop. Every `ready` lease a case seeds beside the one released has its lease alias file, as a ready
#        lease has, so the release's move of the stable alias to it writes nothing to stderr.
#   J3   A lease that is not live holds nothing back: an expired `ready` one of the project, a released one, an
#        unsatisfiable one, a live `ready` one of the project on the other platform and one of another project, each
#        alone: the release starts the one stop.
#   J4   (D158 U1; from v1.20 D252 A9) A host record that is `creating`, no record of the project, or a record on
#        another platform only, asks nothing: the release answers `released`, starts nothing and logs no stop. A record
#        that is `failed` asks the one stop, since its host can run all the same.
#   J5   (D158 U3) A release that fails asks nothing and logs no stop, in two arms: the alias file is another's, which
#        fails the driver's check_release before the record is written `released`; and a file in the lease's folder
#        is held open, which fails the release step itself after the record is written `released` (sp14's arm).
#        Once the cause is gone, the retry of the `released` lease asks the stop, once.
#   J6   (D158 U6) A stop whose start is not begun (a file stands where the host's folder belongs) fails nothing and
#        logs no stop.
#   J7   (D158 U5 b) A `create` made while the host's provision.lock is held, as `down -Unleased` holds it, answers
#        `pending` and starts nothing; a `get` once the lock is let go starts the provisioning run, once.
#
# Each case carries its plant tag in the form scripts\plant-verdict.ps1 reads, `(plant <id>-<name>)`,
# `(plants <id>-<name>, <id>-<name>)` or `(no plant: <why>)`, each tag under 32 characters. The plants are one edit
# under crates\ each, made by conformance\lease-cli\plants\make-stop-plants.ps1 in a `git archive` extraction and never
# in a worktree; their table is in conformance\lease-cli\plants\README.md, "The v1.05 stop plants":
#   sp1-never-asks            The last release never asks the stop.
#   sp2-asks-when-held        The stop is asked with another live lease of the project on the platform left.
#   sp3-asks-unreadable       The stop is asked when the lease state file cannot be read (a crate test shows it: the
#                             CLI reads the file first, so a release never reaches the driver with one it cannot read).
#   sp4-platform-holds        A live lease of the project on another platform holds the stop back.
#   sp5-project-holds         A live lease of another project on the platform holds the stop back.
#   sp6-expired-holds         An expired `ready` lease holds the stop back.
#   sp7-registry-ignored      The stop is asked for a host whose record is `creating`.
#   sp18-failed-unasked       No stop is asked for a host whose record is `failed`.
#   sp8-platform-always       The stop names -Platform on linux/arm64 too.
#   sp9-platform-never        The stop never names -Platform.
#   sp10-no-quiet             The stop leaves out -Quiet.
#   sp11-no-unleased          The stop leaves out -Unleased.
#   sp12-log-unbegun          The stop's log line is written when the start was not begun.
#   sp13-log-form             The stop's log line is not the walks' form.
#   sp14-asks-after-fail      A release step that failed still asks the stop.
#   sp15-release-no-stop      The release asks no stop.
#   sp16-run-ignores-lock     A run is started while the host's provision.lock is held.
#   sp17-provision-args       The stop starts the provisioning run's own arguments, not down's.
#
# Sections enforced: driver.md "The last release's stop", "Release a lease", "The order of a release" and "On a `ready`
# host"; state.md "The release log" and "The order of the locks"; lease-api.md "agentspace lease release" and
# "Changes in v1.05, within v3".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a real
# program: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is
# given and does nothing else. Every write calls Assert-ConformancePath at the call. A stand-in still running at a
# case's end is stopped only after its start time is checked (Use-PvLab). A failure reason never quotes a value the stand-in
# captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-release-stop.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 5 minutes (each stand-in that MUST NOT start is watched for 3 seconds, each that MUST is waited for).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')

$script:JrProject = 'jrcase'
$script:JrArm = 'linux/arm64'
$script:JrAmd = 'linux/amd64'
$stopSec = 'driver.md#the-last-releases-stop'
$releaseSec = 'driver.md#release-a-lease'

# --- What the cases write ---------------------------------------------------------------------------------------

# One host record of the project, in state.md's order, in the state given. A `ready` record carries its instance_type.
function New-JrHost {
  param([Parameter(Mandatory)][string]$Platform, [ValidateSet('creating', 'ready', 'failed')][string]$State = 'ready')
  if ($State -ceq 'ready') { return New-LpHostRecord -Project $script:JrProject -Platform $Platform -State 'ready' -InstanceType $script:LpPlatform[$Platform].Type['m'] }
  return New-LpHostRecord -Project $script:JrProject -Platform $Platform -State $State
}

# One stored lease record of the EC2 driver, in the form of its state, for the platform given.
function New-JrLease {
  param(
    [Parameter(Mandatory)][ValidateSet('pending', 'ready', 'released', 'unsatisfiable')][string]$State,
    [string]$Project = $script:JrProject, [string]$Platform = $script:JrArm, [int]$CreatedAgo = 600, [string]$ExpiresAt, [string]$ReleasedAt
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

# Writes a `ready` record's lease alias file, as a ready lease has one, in the form test-stable-alias-lease-commands.ps1
# seeds it (Get-SaLeaseAliasText): the lease's owner mark, the Host line and the rest. Without it, a release that moves
# the project's stable alias to this lease cannot copy its file and warns on stderr (state.md, "Release, and what it
# leaves", step 2), which no case here is about. The path is built from an alias that matches its pattern
# (Get-CcAliasPath), and the write is checked at the call.
function Write-JrLeaseAlias {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Record)
  $alias = [string]$Record['ssh']['host_alias']
  $path = Get-CcAliasPath $Lab $alias
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path (Split-Path -Parent $path)) | Out-Null
  $text = "# agentspace lease $($Record['id']); seeded by a conformance check`nHost $alias`n  User $($Record['ssh']['user'])`n  ProxyCommand seeded-proxy $alias`n"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $Lab -Path $path), [Text.UTF8Encoding]::new($false).GetBytes($text))
}

# Seeds a case: the host registry (the project's record on the platform in the state given, or none), the lease to be
# released, `ready` and live, and the other leases given, each `ready` one with its lease alias file (Write-JrLeaseAlias).
# Returns the lease to release.
function Initialize-JrWorld {
  param([Parameter(Mandatory)]$Lab, [string]$Platform = $script:JrArm, [string]$HostState = 'ready', [switch]$NoHost, [object[]]$Others = @(), [string]$HostPlatform = '')
  if (-not $HostPlatform) { $HostPlatform = $Platform }
  $records = @()
  if (-not $NoHost) { $records = @((New-JrHost -Platform $HostPlatform -State $HostState)) }
  [void](Set-LpHosts -Lab $Lab -Records $records)
  $lease = New-JrLease -State 'ready' -Platform $Platform -ExpiresAt (Get-LpTime 3000)
  Set-LpLeases -Lab $Lab -Records (@($lease) + @($Others))
  foreach ($o in $Others) { if ($o['state'] -ceq 'ready') { Write-JrLeaseAlias -Lab $Lab -Record $o } }
  return $lease
}

# --- What a case compares ------------------------------------------------------------------------------------------

# The problems with the release's own answer: exit 0, nothing on stderr, one document that validates, state released,
# the lease's ID and project.
function Get-JrReleasedProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Id)
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-ConformanceSuccessProblems -Run $Run)) { $p.Add($x) }
  $doc = $Run.Json
  if ($doc -is [hashtable]) {
    if ($doc['state'] -cne 'released') { $p.Add("The lease's state is '$($doc['state'])', not released") }
    if ($doc['id'] -cne $Id) { $p.Add('The document is of another lease') }
  }
  return , $p
}

# The problems with the stop a release MUST have asked: the stand-in started once, with exactly the arguments
# down -Host <project> [-Platform <platform>] -Unleased -Quiet, parsed as the program received them. A check MUST NOT
# assert on the quoting of the line the driver wrote.
function Get-JrStopStartedProblems {
  param([Parameter(Mandatory)]$StandIn, [Parameter(Mandatory)][string]$Platform, [int]$StartWaitSeconds = 10, [string]$HostnamePart)
  $p = [System.Collections.Generic.List[string]]::new()
  $n = Wait-PvStarted -StandIn $StandIn -Count 1 -TimeoutSeconds $StartWaitSeconds
  if ($n -lt 1) { $p.Add("The stand-in was not started within $StartWaitSeconds seconds"); return , $p }
  $calls = @(Wait-PvCalls -StandIn $StandIn -Count 1 -TimeoutSeconds 40)
  if ($calls.Count -lt 1) { $p.Add('The stand-in was started but wrote no record within 40 seconds') }
  Start-Sleep -Seconds 2
  $lines = @(Get-PvStartedLines $StandIn)
  if ($lines.Count -ne 1) { $p.Add("The stand-in was started $($lines.Count) times, not once") }
  if ($calls.Count -ge 1) {
    $target = $script:JrProject
    if ($HostnamePart) { $target += ".$HostnamePart" }
    $want = @('down', '-Host', $target)
    if ($HostnamePart -or $Platform -cne $script:JrArm) { $want += @('-Platform', $Platform) }
    $want += @('-Unleased', '-Quiet')
    $argv = @($calls[0]['args'])
    if (($argv -join '|') -cne ($want -join '|')) { $p.Add("The stand-in's arguments are not $($want -join ' '): it got $($argv.Count) arguments") }
  }
  return , $p
}

# The lines of release.log that name the lease, in order, and the problems with them: with -Asked, exactly one stop
# line, the last, in the form `<time> lease=<id> stop asked project=<project> platform=<platform>[ host=<host name>]`; without it none,
# and no line that names a stop at all.
function Get-JrLogProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Platform, [switch]$Asked, [string]$HostName)
  $p = [System.Collections.Generic.List[string]]::new()
  $path = Join-Path $Lab.StateDir 'release.log'
  $lines = @()
  if (Test-Path -LiteralPath $path -PathType Leaf) { $lines = @(Read-ConformanceLines $path | Where-Object { $_ -like "* lease=$Id *" }) }
  $form = '\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z lease=' + [regex]::Escape($Id) + ' stop asked project=' + [regex]::Escape($script:JrProject) + ' platform=' + [regex]::Escape($Platform)
  if ($HostName) { $form += ' host=' + [regex]::Escape($HostName) }
  $form += '\z'
  $stops = @($lines | Where-Object { $_ -cmatch $form })
  $named = @($lines | Where-Object { $_ -like '* stop *' })
  if ($named.Count -ne $stops.Count) { $p.Add('A line of release.log names a stop and is not in the form of the spec') }
  if ($Asked) {
    if ($stops.Count -ne 1) { $p.Add("release.log holds $($stops.Count) stop lines for the lease, not 1") }
    elseif ($lines.Count -lt 2 -or $lines[$lines.Count - 1] -cnotmatch $form) { $p.Add('The stop line is not the last line of the lease, after the walks line') }
  } elseif ($stops.Count -ne 0) { $p.Add("release.log holds $($stops.Count) stop lines for the lease, not 0") }
  return , $p
}

# The registry's bytes, as a hash, so that a case sees a release leave hosts.json as it was.
function Get-JrHostsProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Before)
  $p = [System.Collections.Generic.List[string]]::new()
  if ((Get-PvHostsHash $Lab) -cne $Before) { $p.Add('hosts.json was changed by the release') }
  return , $p
}

# One release of the lease with the stand-in, and the problems with all of it for a stop that MUST be asked (-Asked) or
# MUST NOT: the answer, the stand-in, release.log and the registry.
function Get-JrReleaseProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Lease, [Parameter(Mandatory)]$StandIn, [Parameter(Mandatory)][string]$Platform, [switch]$Asked, [string]$HostnamePart)
  $hostName = if ($HostnamePart) { "$script:JrProject.$($Platform.Replace('/', '-')).$HostnamePart" } else { '' }
  $before = Get-PvHostsHash $Lab
  $run = Invoke-PvLease -Lab $Lab -Arguments @('release', [string]$Lease['id']) -StandIn $StandIn
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-JrReleasedProblems -Run $run -Id ([string]$Lease['id']))) { $p.Add($x) }
  if ($Asked) { foreach ($x in (Get-JrStopStartedProblems -StandIn $StandIn -Platform $Platform -HostnamePart $HostnamePart)) { $p.Add($x) } }
  else { foreach ($x in (Get-PvNoStartProblems -StandIn $StandIn)) { $p.Add($x) } }
  foreach ($x in (Get-JrLogProblems -Lab $Lab -Id ([string]$Lease['id']) -Platform $Platform -Asked:$Asked -HostName $hostName)) { $p.Add($x) }
  foreach ($x in (Get-JrHostsProblems -Lab $Lab -Before $before)) { $p.Add($x) }
  return , $p
}

# ---- J1 ----------------------------------------------------------------------------------------------------------
foreach ($plat in $script:JrArm, $script:JrAmd) {
  $platL = $plat
  Use-PvLab -Name "J1 ($stopSec; D153 F3, D158 U2): On $platL, the release of the project's last live lease, its record ready, asks the one stop" -Body {
    param($lab)
    $lease = Initialize-JrWorld -Lab $lab -Platform $platL
    $standIn = New-PvStandIn -Lab $lab -Name 'stop'
    $results = [ordered]@{}
    # sp8 names -Platform on linux/arm64, which only the arm64 lab shows, and sp9 leaves it out off linux/arm64, which
    # only the amd64 lab shows: each lab carries the one of the two it fails on, so that neither passes tagged.
    $platPlant = if ($platL -ceq $script:JrArm) { 'sp8-platform-always' } else { 'sp9-platform-never' }
    $results["starts the stand-in once with exactly down -Host <project> [-Platform <platform>] -Unleased -Quiet, answers released as it did, adds the one stop line to release.log after the walks line and leaves hosts.json as it was (plants sp1-never-asks, $platPlant, sp10-no-quiet, sp11-no-unleased, sp13-log-form, sp15-release-no-stop, sp17-provision-args)"] = Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $platL -Asked
    return $results
  }
}

Use-PvLab -Name "J1 ($stopSec, D259 H10): Only the named host loses its last lease" -Body {
  param($lab)
  $original = New-JrHost -Platform $script:JrArm
  $named = New-LpHostRecord -Project $script:JrProject -NoInstanceId -InstanceType $script:LpPlatform[$script:JrArm].Type['m'] | ConvertFrom-Json -AsHashtable
  $named['host'] = 'build'
  $named['stack'] += '--build'
  [void](Set-LpHosts -Lab $lab -Records @($original, ($named | ConvertTo-Json -Compress)))
  $lease = New-JrLease -State ready -ExpiresAt (Get-LpTime 3000)
  $lease['host'] = 'build'
  $other = New-JrLease -State ready -ExpiresAt (Get-LpTime 3000)
  Set-LpLeases -Lab $lab -Records @($other, $lease)
  Write-JrLeaseAlias -Lab $lab -Record $other
  $standIn = New-PvStandIn -Lab $lab -Name 'stop'
  $p = Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $script:JrArm -Asked -HostnamePart build
  return , @{ 'Asks down on the named host and records its full name (plants sp1-never-asks, sp13-log-form)' = $p }
}

# ---- J2 -----------------------------------------------------------------------------------------------------------
foreach ($arm in @(
    @{ Label = 'a live ready lease'; Make = { New-JrLease -State 'ready' -ExpiresAt (Get-LpTime 3000) } }
    @{ Label = 'a live pending lease'; Make = { New-JrLease -State 'pending' -CreatedAgo 60 } })) {
  $sub = $arm
  Use-PvLab -Name "J2 ($stopSec; D153 F3, D158 U1): With the project's record ready and $($sub.Label) of the project on the platform beside it, the release of the other starts nothing" -Body {
    param($lab)
    $lease = Initialize-JrWorld -Lab $lab -Others @((& $sub.Make))
    $standIn = New-PvStandIn -Lab $lab -Name 'stop'
    return , @{ 'answers released, starts nothing, logs no stop and leaves hosts.json as it was (plant sp2-asks-when-held)' = (Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $script:JrArm) }
  }
}

# ---- J3 -----------------------------------------------------------------------------------------------------------
foreach ($arm in @(
    @{ Label = 'an expired ready lease of the project'; Tag = '(plant sp6-expired-holds)'
      Make = { New-JrLease -State 'ready' -CreatedAgo 7200 -ExpiresAt (Get-LpTime -3600) } }
    @{ Label = 'a released lease of the project, its expires_at still to come'; Tag = '(no plant: a released lease is no lease the driver counts live, and no one-edit plant of the count differs from sp6 and sp2)'
      Make = { New-JrLease -State 'released' -CreatedAgo 600 -ExpiresAt (Get-LpTime 3000) -ReleasedAt (Get-LpTime -300) } }
    @{ Label = 'an unsatisfiable lease of the project'; Tag = '(no plant: an unsatisfiable lease is no lease the driver counts live, and no one-edit plant of the count differs from sp6 and sp2)'
      Make = { New-JrLease -State 'unsatisfiable' } }
    @{ Label = 'a live ready lease of the project on linux/amd64'; Tag = '(plant sp4-platform-holds)'
      Make = { New-JrLease -State 'ready' -Platform $script:JrAmd -ExpiresAt (Get-LpTime 3000) } }
    @{ Label = 'a live ready lease of another project'; Tag = '(plant sp5-project-holds)'
      Make = { New-JrLease -State 'ready' -Project 'jrother' -ExpiresAt (Get-LpTime 3000) } })) {
  $sub = $arm
  Use-PvLab -Name "J3 ($stopSec; D153 F3): With the project's linux/arm64 record ready and $($sub.Label), which does not hold the host, the release of the project's linux/arm64 lease" -Body {
    param($lab)
    $lease = Initialize-JrWorld -Lab $lab -Others @((& $sub.Make))
    $standIn = New-PvStandIn -Lab $lab -Name 'stop'
    return , @{ "asks the one stop with exactly down -Host <project> -Unleased -Quiet, and logs it $($sub.Tag)" = (Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $script:JrArm -Asked) }
  }
}

# ---- J4 -----------------------------------------------------------------------------------------------------------
foreach ($arm in @(
    @{ Label = 'a record that is creating'; Args = @{ HostState = 'creating' }; Tag = '(plant sp7-registry-ignored)' }
    @{ Label = 'no record of the project'; Args = @{ NoHost = $true }; Tag = '(no plant: with no record sp7 still finds none, and no one-edit plant of the read differs from sp7)' }
    @{ Label = 'a record on linux/amd64 only'; Args = @{ HostPlatform = $script:JrAmd }; Tag = '(no plant: the record is looked up by project and platform, so sp7 still finds none for linux/arm64)' })) {
  $sub = $arm
  Use-PvLab -Name "J4 ($stopSec; D158 U1): With $($sub.Label) for the project's linux/arm64 host and no other lease, the release of the project's last lease" -Body {
    param($lab)
    $splat = $sub.Args
    $lease = Initialize-JrWorld -Lab $lab @splat
    $standIn = New-PvStandIn -Lab $lab -Name 'stop'
    return , @{ "answers released, starts nothing, logs no stop and leaves hosts.json as it was $($sub.Tag)" = (Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $script:JrArm) }
  }
}

Use-PvLab -Name "J4 ($stopSec; D252 A9): With a record that is failed for the project's linux/arm64 host and no other lease, the release of the project's last lease" -Body {
  param($lab)
  $lease = Initialize-JrWorld -Lab $lab -HostState 'failed'
  $standIn = New-PvStandIn -Lab $lab -Name 'stop'
  return , @{ 'asks the one stop with exactly down -Host <project> -Unleased -Quiet, and logs it (plant sp18-failed-unasked)' = (Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $script:JrArm -Asked) }
}

# ---- J5 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "J5 ($releaseSec; D158 U3): With the lease's alias file another's, the release step fails, and once it is the lease's again the retry of the released lease" -Body {
  param($lab)
  $lease = Initialize-JrWorld -Lab $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'stop'
  $results = [ordered]@{}
  $aliasPath = Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $lab.SshDir "agentspace.d\$($lease['ssh']['host_alias'])")
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path (Split-Path -Parent $aliasPath)) | Out-Null
  $foreign = "# not an agentspace alias`n"
  [IO.File]::WriteAllBytes($aliasPath, [Text.UTF8Encoding]::new($false).GetBytes($foreign))
  $failed = Invoke-PvLease -Lab $lab -Arguments @('release', [string]$lease['id']) -StandIn $standIn
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-ConformanceErrorProblems -Run $failed -Code 'internal')) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  foreach ($x in (Get-JrLogProblems -Lab $lab -Id ([string]$lease['id']) -Platform $script:JrArm)) { $p.Add($x) }
  # No plant: the owner mark is the driver's check_release, which the CLI asks before it writes the record released
  # and before the driver's release step, so sp14's edit, in that step, is never reached; the arm below reaches it.
  $results['the release exits 1 with internal, starts nothing and logs no stop (no plant: the owner mark fails check_release, before the release step that sp14 edits)'] = $p
  # The alias file is the lease's again: the retry finishes the release and asks the stop.
  [IO.File]::Delete($aliasPath)
  $retry = Invoke-PvLease -Lab $lab -Arguments @('release', [string]$lease['id']) -StandIn $standIn
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-JrReleasedProblems -Run $retry -Id ([string]$lease['id']))) { $p.Add($x) }
  foreach ($x in (Get-JrStopStartedProblems -StandIn $standIn -Platform $script:JrArm)) { $p.Add($x) }
  foreach ($x in (Get-JrLogProblems -Lab $lab -Id ([string]$lease['id']) -Platform $script:JrArm -Asked)) { $p.Add($x) }
  $results['the retry answers released, starts the stand-in once with exactly down -Host <project> -Unleased -Quiet and logs the stop once (plants sp1-never-asks, sp15-release-no-stop)'] = $p
  return $results
}

# The release step itself fails, after the record is written released: a file in the lease's folder is held open with
# no sharing, so the folder cannot be deleted (state.md, "Release, and what it leaves"; the technique of
# test-unmet-release-partial.ps1). With the record released no live lease is left, so only D158 U3 keeps the stop from
# being asked, which is what sp14 breaks. The hold is on a file in the throwaway home, made by Open-PvLock after
# Assert-ConformancePath, and is let go before the retry and again by Use-PvLab's cleanup.
Use-PvLab -Name "J5 ($releaseSec; D158 U3): With a file in the lease's folder held open, so that the release step fails after the record is written released, the release and, once the file is let go, its retry" -Body {
  param($lab)
  $lease = Initialize-JrWorld -Lab $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'stop'
  $results = [ordered]@{}
  $id = [string]$lease['id']
  $held = Open-PvLock -Lab $lab -Path (Join-Path (Get-CcLeaseDir $lab $id) 'id_ed25519')
  $failed = Invoke-PvLease -Lab $lab -Arguments @('release', $id) -StandIn $standIn
  $rec = Get-CcRecord $lab $id
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-ConformanceErrorProblems -Run $failed -Code 'internal')) { $p.Add($x) }
  if ($null -eq $rec -or $rec['state'] -cne 'released') { $p.Add('The record is not released after the failed release step, so the case does not reach the step it is about') }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  foreach ($x in (Get-JrLogProblems -Lab $lab -Id $id -Platform $script:JrArm)) { $p.Add($x) }
  $results['the release exits 1 with internal, leaves the record released, starts nothing and logs no stop (plant sp14-asks-after-fail)'] = $p
  $held.Dispose()
  $retry = Invoke-PvLease -Lab $lab -Arguments @('release', $id) -StandIn $standIn
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-JrReleasedProblems -Run $retry -Id $id)) { $p.Add($x) }
  foreach ($x in (Get-JrStopStartedProblems -StandIn $standIn -Platform $script:JrArm)) { $p.Add($x) }
  foreach ($x in (Get-JrLogProblems -Lab $lab -Id $id -Platform $script:JrArm -Asked)) { $p.Add($x) }
  if (Test-Path -LiteralPath (Get-CcLeaseDir $lab $id)) { $p.Add('The lease folder is still there after the retry') }
  $results['the retry answers released, removes the lease folder, starts the stand-in once and logs the stop once (plants sp1-never-asks, sp15-release-no-stop)'] = $p
  return $results
}

# ---- J6 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "J6 ($stopSec; D158 U6): With a file where the host's folder belongs, so that the start of the stop is not begun, the release of the project's last lease" -Body {
  param($lab)
  $lease = Initialize-JrWorld -Lab $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'stop'
  $blocker = Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $lab.UserProfile '.agentspace\hosts')
  [IO.File]::WriteAllBytes($blocker, [byte[]]@(0x78))
  return , @{ 'answers released, starts nothing and logs no stop, since the start was not begun (plant sp12-log-unbegun)' = (Get-JrReleaseProblems -Lab $lab -Lease $lease -StandIn $standIn -Platform $script:JrArm) }
}

# ---- J7 -----------------------------------------------------------------------------------------------------------
Use-PvLab -Name "J7 ($stopSec, D158 U5 b; driver.md#starting-a-provisioning-run): With the project's record ready and no lease, and the host's provision.lock held as a stop holds it, a create" -Body {
  param($lab)
  [void](Set-LpHosts -Lab $lab -Records @((New-JrHost -Platform $script:JrArm)))
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $results = [ordered]@{}
  $held = Open-PvLock -Lab $lab -Path (Get-LpProvisionLock -Lab $lab -Project $script:JrProject -Platform $script:JrArm)
  $made = Invoke-LpCreate -Lab $lab -Project $script:JrProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  $p = Get-PvPendingDocProblems -Run $made -Project $script:JrProject
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  $results['answers pending, never ready, and starts nothing while the lock is held (plant sp16-run-ignores-lock)'] = $p
  $held.Dispose()
  $p = [System.Collections.Generic.List[string]]::new()
  if ($made.Json -isnot [hashtable] -or $made.Json['state'] -cne 'pending') { $p.Add('There is no pending lease to read') }
  else {
    $get = Invoke-PvLease -Lab $lab -Arguments @('get', [string]$made.Json['id']) -StandIn $standIn
    foreach ($x in (Get-PvPendingDocProblems -Run $get -Project $script:JrProject)) { $p.Add("get: $x") }
    foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project $script:JrProject)) { $p.Add($x) }
  }
  # No plant: under sp16 the create has started the run already, and the 5-minute spacing of driver.md, "Starting a
  # provisioning run", keeps the get from starting another, so this result would pass on it. The first result fails on sp16.
  $results['a get once the lock is let go starts the provisioning run, once, with exactly provision -Host <project> (no plant: under sp16 the create started the run, and the spacing keeps the get from another)'] = $p
  return $results
}

Exit-ConformanceRun
