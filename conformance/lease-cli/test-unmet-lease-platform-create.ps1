#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# EXPECTED TO FAIL against the installed v0.11 programs, which answer unsatisfiable for linux/amd64 and
# windows/amd64: every create here that is met answers unsatisfiable there. A v0.12 build MUST pass every result
# line (docs/conformance.md, "The files that are expected to fail").
#
# A conformance check under D34: it drives the lease CLI only as a separate process, through what docs/lease-api.md,
# docs/driver.md and docs/state.md document, with v0.07's recording stand-in for the provisioning run (a program
# outside agentspace). See docs/conformance.md. Cases of E0.12-T04-S01 (card #0261), the creates that v0.12 meets,
# each named by its row in docs/driver.md, "Conformance cases for v0.12" (D91, D93, D94, D95):
#   M1   For each of linux/amd64 and windows/amd64, with no --profile, a create for a project whose record on that
#        platform is ready at the type of the platform's default size (linux/amd64's m, windows/amd64's xl; D206 G4b), with no other lease (from v1.05, the harness's holder lease
#        alone; D153 F1), answers ready, exit 0, a document that
#        validates, with the platform asked for, the platform's default profile and its user, an alias file that logs
#        in as the user and names the host's own host-key name; it starts nothing and leaves the registry as it was.
#   M15  A windows/amd64 lease made ready as M1 does: renew answers a new expires_at with ssh.user still agent and, from
#        v1.15 (D206 W4a, #0555), starts its home's quiet ssh stand-in once, with the arguments that run the host's stamp
#        program; and release succeeds, starting no ssh, removes the alias file and the lease folder and appends one
#        release.log line, with a hosts.json that is not valid, since neither reads it.
#   LP1  (lease-api.md, "Size": the sizes each platform supports; D93, D94, D193; from v1.0 xs on the two Linux platforms,
#        D131; from D249 W1 l and larger alone on windows/amd64; 4xl is D206 G4d's.) For each of the two new platforms and each size its table
#        holds, a record ready at that size's type answers ready for it: xs to 4xl on linux/amd64, whose xs type is
#        c8a.large, and l, xl, 2xl and 4xl on windows/amd64. Each case that
#        a plant of docs/conformance.md, "v1.0-T03-S02's cases and plants", is meant to fail on names it, in the form
#        scripts\plant-verdict.ps1 reads. A size under l on windows/amd64 is unsupported (X4 of
#        test-unmet-lease-platform-hosts.ps1, and W6 of test-windows-sizes.ps1).
#   LP2  (lease-api.md, "Profile", pin P25: a stored record is never re-derived.) A stored unsatisfiable lease on
#        windows/amd64 with agent-linux, as v0.11 wrote it, is printed by get and list as it was stored.
# A stand-in that MUST NOT start is watched once, after a home's last create, and its problems join the last check that home reports,
# so that no result line passes only because a build started nothing, as v0.11 starts nothing for a platform it refuses.
# Sections enforced: driver.md "What it supports", "Sizes and instance types", "Where it places a lease", "On a ready
# host" and "Renew and release"; lease-api.md "Platform", "Profile", "Size" and "Fields"; state.md "The host registry",
# "A host's platform and names" and "A lease alias for a host".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a
# real run: every create here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it
# is given and makes no host. No program of agentspace's but the lease CLI is started, only through the harness.
# Every write calls Assert-ConformancePath at the call, through the helpers of provision-standin.ps1,
# lease-cli-common.ps1 and lease-platform-common.ps1. A failure reason never quotes a value the stand-in captured.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-unmet-lease-platform-create.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 35 seconds.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')

# A project of the cases' own, other than swimcoach (driver.md, "Conformance cases for v0.12").
$script:CpProject = 'platcase'
$where = 'driver.md#where-it-places-a-lease'

# ---- M1 -----------------------------------------------------------------------------------------------------
foreach ($plat in 'linux/amd64', 'windows/amd64') {
  $sub = @{ Platform = $plat }
  Use-PvLab -Name "M1 ($where): For $plat, with no --profile and no --size but --yes, a create for a project whose record there is ready at the default size's type, beside the harness's holder lease alone, answers ready with the platform's default profile and user, an alias file naming the host's own host-key name, starts nothing and leaves the registry as it was" -Body {
    param($lab)
    [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project $script:CpProject -Platform $sub.Platform -InstanceType $script:LpPlatform[$sub.Platform].Type[$script:LpPlatform[$sub.Platform].Default])))
    # From v1.05 a ready record with no live ready lease of the project there answers pending (D153 F1, D156 T4): the
    # harness's holder lease, on the platform, holds the host, and is in the snapshot before the create.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $script:CpProject -Platform $sub.Platform)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $before = Get-LpSnapshot $lab
    $run = Invoke-LpCreate -Lab $lab -Project $script:CpProject -Extra @('--platform', $sub.Platform, '--yes') -StandIn $standIn
    $p = Get-LpReadyProblems -Lab $lab -Run $run -Project $script:CpProject -Platform $sub.Platform -Size $script:LpPlatform[$sub.Platform].Default
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
    foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
    return , $p
  }
}

# ---- M15 ----------------------------------------------------------------------------------------------------
Use-PvLab -Name "M15 (driver.md#renew-and-release, D95; lease-api.md#agentspace-lease-renew, D206 W4a): A windows/amd64 lease made ready as M1 does is renewed with ssh.user still agent, one ssh running the host's stamp program, and released, which removes its alias file and folder and appends one release.log line, with a hosts.json that is not valid, since neither reads it (plants rh2-renew-no-ssh, rh11-arguments, rh13-windows-left, rh14-windows-true)" -Body {
  param($lab)
  # A renew of a ready Windows lease makes one ssh (D206 W4a); the quiet stand-in is this home's ssh (D172 K7).
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
  [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project $script:CpProject -Platform 'windows/amd64' -InstanceType $script:LpPlatform['windows/amd64'].Type[$script:LpPlatform['windows/amd64'].Named])))
  # The harness's holder lease holds the host, as in M1 (D153 F1).
  [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $script:CpProject -Platform 'windows/amd64')
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $made = Invoke-LpCreate -Lab $lab -Project $script:CpProject -Extra @('--platform', 'windows/amd64', '--size', 'xl') -StandIn $standIn
  $p = Get-LpReadyProblems -Lab $lab -Run $made -Project $script:CpProject -Platform 'windows/amd64'
  if ($made.Json -isnot [hashtable] -or $made.Json['state'] -cne 'ready' -or $p.Count -gt 0) { $p.Insert(0, 'The windows/amd64 lease was not made'); return , $p }
  $id = [string]$made.Json['id']
  $alias = [string]$made.Json['ssh']['host_alias']
  $aliasFile = Get-CcAliasPath $lab $alias
  $leaseDir = Get-CcLeaseDir $lab $id
  # The check makes the registry not valid after the create: neither renew nor release reads it.
  $garbage = "this is not json`n"
  Write-PvText -Lab $lab -Path (Get-PvHostsPath $lab) -Text $garbage
  $hostsBefore = Get-PvHostsHash $lab
  $logPath = Join-Path $lab.StateDir 'release.log'
  $logBefore = if (Test-Path -LiteralPath $logPath -PathType Leaf) { @(Read-ConformanceLines $logPath).Count } else { 0 }
  # The renew's expires_at is its own issue time plus the lease's TTL (lease-api.md, "Times"), read against this check's clock
  # around the renew, never against the create's output. The wait keeps the create's expiry outside that window, slack included.
  Start-Sleep -Milliseconds 2200
  $renewStart = Get-CcNowSecond
  $renew = Invoke-PvLease -Lab $lab -Arguments @('renew', $id) -StandIn $standIn
  $renewEnd = Get-CcNowSecond
  foreach ($x in (Get-ConformanceSuccessProblems -Run $renew)) { $p.Add("Renew: $x") }
  if ($renew.Json -is [hashtable]) {
    if ($renew.Json['state'] -cne 'ready') { $p.Add('Renew: the lease is not ready') }
    if ($renew.Json['ssh'] -isnot [hashtable] -or $renew.Json['ssh']['user'] -cne 'agent') { $p.Add('Renew: ssh.user is not agent') }
    if ($renew.Json['platform'] -cne 'windows/amd64' -or $renew.Json['profile'] -cne 'agent-windows') { $p.Add('Renew: the platform or the profile changed') }
    if ($renew.Json['ttl_seconds'] -ne $made.Json['ttl_seconds']) { $p.Add('Renew: ttl_seconds is not the lease''s') }
    $ttl = [double]$renew.Json['ttl_seconds']
    if (-not (Test-PvTimeBetween -Time ([string]$renew.Json['expires_at']) -Before $renewStart.AddSeconds($ttl) -After $renewEnd.AddSeconds($ttl))) { $p.Add('Renew: expires_at is not the renew''s issue time plus the lease''s TTL') }
  }
  # The renew's one ssh, and its exact arguments. The stand-in records the raw %*, where an argument that is quoted whole and holds no
  # space is one the program was given bare, so those quotes come off; the last argument holds spaces and keeps its own.
  $sshCalls = Get-ConformanceQuietSshCalls -ConformanceHome $lab
  if ($sshCalls.Count -ne 1) { $p.Add("Renew: the ssh stand-in was started $($sshCalls.Count) time(s), not once") }
  else {
    $given = $sshCalls[0].Arguments -creplace '(?<=\A| )"([^" ]+)"(?= |\z)', '$1'
    $wanted = "-o BatchMode=yes -o ClearAllForwardings=yes $alias `"C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -File C:/ProgramData/agentspace/bin/agentspace-touch.ps1`""
    if ($given -cne $wanted) { $p.Add('Renew: the ssh was not given -o BatchMode=yes -o ClearAllForwardings=yes, the lease''s host alias and the one argument that runs the host''s stamp program') }
  }
  $release = Invoke-PvLease -Lab $lab -Arguments @('release', $id) -StandIn $standIn
  foreach ($x in (Get-ConformanceSuccessProblems -Run $release)) { $p.Add("Release: $x") }
  if ($release.Json -is [hashtable] -and $release.Json['state'] -cne 'released') { $p.Add('Release: the lease is not released') }
  $sshAfter = Get-ConformanceQuietSshCalls -ConformanceHome $lab
  if ($sshAfter.Count -ne $sshCalls.Count) { $p.Add('Release: the ssh stand-in was started by a release') }
  if (Test-Path -LiteralPath $aliasFile) { $p.Add('Release: the alias file is still there') }
  if (Test-Path -LiteralPath $leaseDir) { $p.Add('Release: the lease folder is still there') }
  $lines = @(if (Test-Path -LiteralPath $logPath -PathType Leaf) { Read-ConformanceLines $logPath })
  if ($lines.Count -ne $logBefore + 1) { $p.Add("Release: release.log gained $($lines.Count - $logBefore) lines, not 1") }
  elseif ($lines[$lines.Count - 1] -cnotmatch "\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z lease=$([regex]::Escape($id)) ") { $p.Add('Release: the release.log line is not a time, the lease ID and a text') }
  if ((Get-PvHostsHash $lab) -cne $hostsBefore) { $p.Add('hosts.json was written by a renew or a release') }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , $p
}

# ---- LP1 -----------------------------------------------------------------------------------------------------
# A record ready at exactly the size's type places the lease ready while another live ready lease holds the host (row 3;
# from v1.05 the harness's holder lease, D153 F1), so one home serves all the sizes of a platform, the record being
# rewritten to each size's type before its create.
foreach ($plat in 'linux/amd64', 'windows/amd64') {
  $sub = @{ Platform = $plat }
  Use-PvLab -Name "LP1 (lease-api.md#size, D93, D94): For $($sub.Platform)," -Body {
    param($lab)
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $script:CpProject -Platform $sub.Platform)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    Set-ConformanceListedElsewhere -ConformanceHome $lab -AllSizes -Name $script:CpProject
    $sizes = @(foreach ($s in 'xs', 's', 'm', 'l', 'xl', '2xl', '4xl') { if ($script:LpPlatform[$sub.Platform].Type.ContainsKey($s)) { $s } })
    foreach ($size in $sizes) {
      [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project $script:CpProject -Platform $sub.Platform -InstanceType $script:LpPlatform[$sub.Platform].Type[$size])))
      $before = Get-LpSnapshot $lab
      $run = Invoke-LpCreate -Lab $lab -Project $script:CpProject -Extra @('--platform', $sub.Platform, '--size', $size) -StandIn $standIn
      $p = Get-LpReadyProblems -Lab $lab -Run $run -Project $script:CpProject -Platform $sub.Platform -Size $size
      foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
      if ($run.Json -is [hashtable] -and $run.Stdout -match '(?i)m8a|xlarge|\.large|instance') { $p.Add('The document names a machine type') }
      # The stand-in that MUST NOT start is watched once, after the last create, and its problems join the last check's.
      if ($size -ceq '4xl') { foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) } }
      $tag = switch ("$($sub.Platform) $size") {
        'linux/amd64 xs' { ' (plant p12-xs-unsupported)' }
        'windows/amd64 l' { ' (plant ws1-win-column-no-l)' }
        'windows/amd64 xl' { ' (plant p9-intel-on-windows)' }
        'linux/amd64 4xl' { ' (plant xs4-amd64-column-no-4xl)' }
        'windows/amd64 2xl' { ' (plant wr3-win-floors-linux)' }
        'windows/amd64 4xl' { ' (plants wr3-win-floors-linux, xs5-win-column-no-4xl)' }
        default { '' }
      }
      $results["create --size $size, with a record ready at its type, answers ready with the size asked for$(if ($size -ceq '4xl') { ", and none of the creates of the platform starts the stand-in" })$tag"] = $p
    }
    return $results
  }
}

# ---- LP2 -----------------------------------------------------------------------------------------------------
# A lease created before v0.12 with --platform windows/amd64 and no --profile is stored unsatisfiable with agent-linux
# and v0's message. v0.12 prints it as it was stored: the default is chosen at create and never re-derived (pin P25).
Use-PvLab -NoCa -Name "LP2 (lease-api.md#profile, pin P25): A stored unsatisfiable windows/amd64 lease with agent-linux and v0's message is printed by get and by list as it was stored, never re-derived as agent-windows or met" -Body {
  param($lab)
  $id = [guid]::NewGuid().ToString()
  $stored = [ordered]@{
    id = $id; project = $script:CpProject; state = 'unsatisfiable'; platform = 'windows/amd64'; profile = 'agent-linux'; size = 'm'; ttl_seconds = 28800
    created_at = (Get-LpTime -300)
    reasons = @([ordered]@{ code = 'unsupported_platform'; message = "Platform 'windows/amd64' is not supported; v0 supports linux/arm64 only." })
  }
  $record = [ordered]@{}
  foreach ($k in $stored.Keys) { $record[$k] = $stored[$k] }
  $record['driver'] = $script:LpDriver
  Set-LpLeases -Lab $lab -Records @($record)
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $before = Get-LpSnapshot $lab
  $want = ConvertTo-CcCanonical $stored
  $p = [System.Collections.Generic.List[string]]::new()
  $get = Invoke-PvLease -Lab $lab -Arguments @('get', $id) -StandIn $standIn
  foreach ($x in (Get-ConformanceSuccessProblems -Run $get)) { $p.Add("Get: $x") }
  if ($get.Json -is [hashtable] -and (ConvertTo-CcCanonical $get.Json) -cne $want) { $p.Add('Get: the document is not the stored record, member for member') }
  $list = Invoke-PvLease -Lab $lab -Arguments @('list', '--all') -StandIn $standIn
  foreach ($x in (Get-ConformanceSuccessProblems -Run $list -Schema 'lease-list.output.schema.json')) { $p.Add("List: $x") }
  if ($list.Json -is [hashtable]) {
    $items = @($list.Json['leases'])
    if ($items.Count -ne 1 -or (ConvertTo-CcCanonical $items[0]) -cne $want) { $p.Add('List: the one lease is not the stored record, member for member') }
  }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab))) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , $p
}

Exit-ConformanceRun
