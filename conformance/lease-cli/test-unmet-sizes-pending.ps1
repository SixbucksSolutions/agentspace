#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# EXPECTED TO FAIL against the installed v0.08 programs, which know no size classes and no host
# `instance_type`: a `create --size l` is refused there as `unsupported_size`, and a `ready` record is
# never held `pending`. A v0.09 build MUST pass every result line (docs/conformance.md, "The files that
# are expected to fail").
#
# A conformance check under D34: it drives the lease CLI only as a separate process, through what
# docs/lease-api.md, docs/driver.md and docs/state.md document, with a stand-in for the provisioning run
# (a program outside agentspace). See docs/conformance.md.
#
# Cases of E0.09-T04-S01 (card #0205), the rows of docs/driver.md, "Conformance cases for v0.09", in which
# a `create` or a `get` answers `pending` by the host's size, or answers by an implied or a missing type:
#   Z5   A record ready at one size, no live ready lease, a size it does not meet: pending, the stand-in
#        started once with exactly `provision -Host <project>`, the record gaining last_attempt_at only.
#   Z8   A record ready with no instance_type, or one the map does not hold: pending, whatever other
#        leases hold the host, with the stand-in started when a run is due.
#   Z9   Place's side of a run's deploy step: with the project's provision.lock held, a record with no
#        instance_type answers pending and starts nothing; one at the host's size answers ready.
#   Z10  A record whose last_attempt_at is under 5 minutes old: pending, nothing started, the registry
#        as it was; a `get` once the time is 5 minutes old starts the stand-in once.
#   Z12  swimcoach's host, a record ready at m9g.xlarge: --size m answers ready with its host's
#        alias bytes and starts nothing; `--size l` answers pending and starts the stand-in once.
#   Z14  While the project has a pending lease of the EC2 driver at a size in SIZES, every new lease of it
#        is pending (pin P2), the stand-in started by the 5-minute rule (pin P27); a pending record that
#        a run would not place holds nothing (pin P20).
#   Z15  With no hosts.json, swimcoach has no host and, with no entry, is unknown to agentspace at any size (D128,
#        which ends the implied record; from v1.13 a create for it fails with unknown_project, D191 U1).
#   Z16  A create for a listed project writes a registry with its creating record alone, never a seed (D128).
# `place_pending`'s placed, refused and left outcomes are not a lease CLI row: driver.md, "What no stand-in
# for the lease CLI shows", gives them to the driver crate's tests and to the operator's cases of
# E0.09-T04-S02.
# Z1 to Z4, Z6, Z7, Z11 and Z13 are in test-unmet-sizes-place.ps1.
# Cases of E1.0-T03-S02 (card #0301), the resident size xs (D131), on linux/arm64, where its type is c9g.large, the smallest
# type of the map:
#   Z5   widened: a record at c9g.large does not meet m, so with no live ready lease create --size m answers pending; and
#        a record at m9g.large, a larger host, answers a create --size xs pending, the host to be made smaller (row 6).
#   Z8   widened: a record at a type the platform's column does not hold answers a create --size xs pending, whatever
#        holds the host (row 2), among them c8a.large, the type xs has on linux/amd64, which linux/arm64's column lacks.
#   Z14  widened: a stored pending lease at xs is one a run would place, so every new lease of the project is pending.
# Each case that a plant of docs/conformance.md, "v1.0-T03-S02's cases and plants", is meant to fail on names it in the
# form scripts\plant-verdict.ps1 reads. The cases for the other platforms are in test-unmet-lease-platform-create.ps1.
# Sections enforced: driver.md "On a ready host", "Where it places a lease", "Starting a provisioning run"
# and "check_pending"; state.md "The host registry", "The instance type" and "The alias file".
#
# - Each case writes its own hosts.json, projects.json, held provision.lock and lease records, in the
#   throwaway home and in the forms of docs/state.md and schemas/state: compact JSON, UTF-8 with no byte
#   order mark, one line feed. Each file it seeds is checked against its schema before the case runs, and
#   each write calls Assert-ConformancePath at the call. "The registry as it was" is hosts.json byte for
#   byte as the case wrote it.
# - Every `create` and `get` is given AGENTSPACE_PROVISION_CMD, the recording stand-in of
#   provision-standin.ps1 (pin P12), which makes no host. "Starts nothing" is shown by no start after a
#   wait of 3 seconds, as provision-standin.ps1 states. A time relative to now is computed from the
#   check's own clock, in the contract's form.
# - A stored lease record is the form of docs/state.md, "The lease state file". A stored ready record needs
#   no lease folder or alias, since place reads only the record (docs/driver.md, "On a ready host").
# - The program under test is untrusted (docs/conformance.md): a path built from the program's output is
#   built only after its document passed the schema and the patterns. No failure reason quotes a value the
#   stand-in captured. Helpers of this file's own are prefixed Sq.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-unmet-sizes-pending.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 2 minutes.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')

$script:SqProject = 'sizehost'
$script:SqInstanceId = 'i-1234567890abcdef0'
$script:SqUtf8 = [Text.UTF8Encoding]::new($false)

# --- Files a case seeds --------------------------------------------------------------------------------

# One record of the host registry, members in the order of state.md's table: project, stack, state,
# instance_id, instance_type, last_attempt_at. The stack is the project's own, swimcoach's included (D128).
function New-SqRecord {
  param(
    [Parameter(Mandatory)][string]$Project, [ValidateSet('creating', 'ready', 'failed')][string]$State = 'ready',
    [string]$InstanceId, [string]$InstanceType, [string]$LastAttemptAt
  )
  $stack = "agentspace-host-$Project"
  $r = [ordered]@{ project = $Project; stack = $stack; state = $State }
  if ($InstanceId) { $r['instance_id'] = $InstanceId }
  if ($InstanceType) { $r['instance_type'] = $InstanceType }
  if ($LastAttemptAt) { $r['last_attempt_at'] = $LastAttemptAt }
  return $r
}

# swimcoach's record, ready, with the made-up instance ID, by which a ready create names its host (#0585; D210 Y4), and
# with instance_type when one is given.
function New-SqSwimcoach { param([string]$InstanceType) New-SqRecord -Project 'swimcoach' -State 'ready' -InstanceId $script:SqInstanceId -InstanceType $InstanceType }

# The registry's text: compact, with one line feed.
function Get-SqHostsText {
  param([Parameter(Mandatory)]$Records)
  return '{"version":0,"hosts":[' + ((@($Records) | ForEach-Object { ConvertTo-Json -InputObject $_ -Compress -Depth 5 }) -join ',') + ']}' + "`n"
}

# Writes hosts.json from the records, after checking that the text validates against its schema.
function Set-SqHosts {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Records)
  $text = Get-SqHostsText $Records
  if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema 'state/hosts.state.schema.json')) { throw 'The seeded hosts.json does not validate against its schema.' }
  Write-PvText -Lab $Lab -Path (Get-PvHostsPath $Lab) -Text $text
}

# One lease record in state.md's form. A ready record has an expiry and an ssh member, as the schema
# requires; -ExpiresInSeconds is negative for one that has expired. A driver of '' is left out.
function New-SqLease {
  param(
    [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][ValidateSet('pending', 'ready', 'released', 'unsatisfiable')][string]$State,
    [string]$Size = 'm', [string]$Driver = 'ec2', [int]$ExpiresInSeconds = 3600
  )
  $id = [guid]::NewGuid().ToString()
  $now = Get-CcNowSecond
  $r = [ordered]@{
    id = $id; project = $Project; state = $State; platform = 'linux/arm64'; profile = 'agent-linux'; size = $Size
    ttl_seconds = 28800; created_at = (ConvertTo-CcTime $now.AddMinutes(-10))
  }
  switch ($State) {
    'ready' {
      $r['expires_at'] = ConvertTo-CcTime $now.AddSeconds($ExpiresInSeconds)
      $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-$($id.Substring(0, 8))"; user = 'ubuntu' }
    }
    'released' { $r['released_at'] = ConvertTo-CcTime $now.AddMinutes(-5) }
    'unsatisfiable' { $r['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity can be found for the seeded lease.' }) }
  }
  if ($Driver) { $r['driver'] = $Driver }
  return $r
}

# Writes leases.json from the records, after checking that the file validates against its schema.
function Set-SqLeases {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Records)
  Write-CcState $Lab ([ordered]@{ version = 0; leases = @($Records) })
  if (-not (Test-CcStateFile $Lab)) { throw 'The seeded lease state file does not validate against its schema.' }
}

# --- Running the lease CLI -----------------------------------------------------------------------------

# `agentspace lease create --project <project>`, with --size when one is given, and the stand-in named.
function Invoke-SqCreate {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project, [string]$Size, [Parameter(Mandatory)]$StandIn)
  # No case here is about the default size, so a call with none names m (D249 W6 needs a size and a platform, or a yes).
  $a = @('create', '--project', $Project, '--size', $(if ($Size) { $Size } else { 'm' }), '--platform', 'linux/arm64')
  return (Invoke-PvLease -Lab $Lab -Arguments $a -StandIn $StandIn)
}

# --- Assertions ----------------------------------------------------------------------------------------

# The problems with a run that printed a pending lease of the project: Get-PvPendingDocProblems' (the
# success test, no expires_at, released_at, ssh or reasons), the size asked for, and no instance type.
function Get-SqPendingDocProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Size)
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-PvPendingDocProblems -Run $Run -Project $Project)) { $p.Add($x) }
  if ($Run.Json -is [hashtable]) {
    if ($Run.Json['size'] -cne $Size) { $p.Add("The document's size is '$(ConvertTo-ConformanceMasked $Run.Json['size'])', not '$Size'") }
    if ($Run.Stdout -match 'c9g\.|c8a\.|m9g|m8a') { $p.Add('The document names an instance type') }
  }
  return , $p
}

# The problems with a run that printed a ready lease of the project at the size asked for, with an expiry
# and an ssh member, and no instance type.
function Get-SqReadyDocProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Size)
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in (Get-ConformanceSuccessProblems -Run $Run)) { $p.Add($x) }
  $d = $Run.Json
  if ($d -is [hashtable]) {
    if ($d['state'] -cne 'ready') { $p.Add("The lease's state is '$($d['state'])', not ready") }
    if ($d['project'] -cne $Project) { $p.Add('The lease is for another project') }
    if ($d['size'] -cne $Size) { $p.Add("The document's size is '$($d['size'])', not '$Size'") }
    if (-not $d.ContainsKey('expires_at')) { $p.Add('A ready lease carries no expires_at') }
    if (-not ($d['ssh'] -is [hashtable] -and $d['ssh'].ContainsKey('host_alias'))) { $p.Add('A ready lease carries no ssh host_alias') }
    foreach ($m in 'released_at', 'reasons') { if ($d.ContainsKey($m)) { $p.Add("A ready lease carries $m") } }
    if ($Run.Stdout -match 'c9g\.|c8a\.|m9g|m8a') { $p.Add('The document names an instance type') }
  }
  return , $p
}

# The problems with the lease the run answered, as stored in the lease state file: the state, the size, and
# (for a pending one) a driver.
function Get-SqStoredProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State, [Parameter(Mandatory)][string]$Size)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.Json -isnot [hashtable] -or [string]$Run.Json['id'] -cnotmatch '\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z') { $p.Add('There is no lease ID to look up'); return , $p }
  $rec = Get-CcRecord $Lab ([string]$Run.Json['id'])
  if ($null -eq $rec) { $p.Add('The lease is not in the lease state file'); return , $p }
  if ($rec['state'] -cne $State) { $p.Add("The stored lease is '$($rec['state'])', not $State") }
  if ($rec['size'] -cne $Size) { $p.Add("The stored lease's size is '$($rec['size'])', not '$Size'") }
  if ($State -ceq 'pending' -and [string]::IsNullOrEmpty([string]$rec['driver'])) { $p.Add('The stored pending lease carries no driver') }
  if (-not (Test-CcStateFile $Lab)) { $p.Add('The lease state file does not validate against its schema') }
  return , $p
}

# The problems with a stored record that is not byte for byte, by its canonical text, what the case wrote.
function Get-SqRecordAsWasProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Canonical, [Parameter(Mandatory)][string]$What)
  $p = [System.Collections.Generic.List[string]]::new()
  $rec = Get-CcRecord $Lab $Id
  if ($null -eq $rec) { $p.Add("The $What record is gone from the lease state file") }
  elseif ((ConvertTo-CcCanonical $rec) -cne $Canonical) { $p.Add("The $What record changed") }
  return , $p
}

# The problems with the stand-in's arguments naming an instance type: its started.log line holds none.
function Get-SqNoTypeArgProblems {
  param([Parameter(Mandatory)]$StandIn)
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($l in @(Get-PvStartedLines $StandIn)) { if ($l -match '(?i)InstanceType') { $p.Add('The stand-in was given an -InstanceType') } }
  return , $p
}

# The problems with hosts.json after a run that was due: the registry is the seed's records, the project's
# with last_attempt_at added, within the command's run, and nothing else changed, byte for byte.
function Get-SqGainProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Seed, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][DateTime]$Before, [Parameter(Mandatory)][DateTime]$After)
  $p = [System.Collections.Generic.List[string]]::new()
  $rec = Get-PvHostRecord $Lab $Project
  if ($null -eq $rec) { $p.Add('hosts.json holds no record for the project'); return , $p }
  $time = [string]$rec['last_attempt_at']
  if (-not (Test-PvTimeBetween -Time $time -Before $Before -After $After)) { $p.Add('last_attempt_at is not within the command''s run') }
  $want = foreach ($r in @($Seed)) {
    if ($r['project'] -ceq $Project) {
      $c = [ordered]@{}
      foreach ($k in $r.Keys) { $c[$k] = $r[$k] }
      $c['last_attempt_at'] = $time
      $c
    } else { $r }
  }
  foreach ($x in (Get-PvHostsTextProblems -Lab $Lab -Expected (Get-SqHostsText @($want)))) { $p.Add($x) }
  return , $p
}

# The problems with hosts.json not being byte for byte what it was before the run.
function Get-SqRegistryAsWasProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Hash)
  $p = [System.Collections.Generic.List[string]]::new()
  if ((Get-PvHostsHash $Lab) -cne $Hash) { $p.Add('hosts.json is not as it was') }
  return , $p
}

# --- swimcoach's alias bytes (state.md, "A lease alias for a host") ------------------------------------------

# The lines of a swimcoach lease's alias file after its owner mark, exactly as state.md gives them, with the
# trailing line feed: the host's key named in two lines, HostKeyAlias agentspace-host.swimcoach and then
# UserKnownHostsFile (D128). Every path is built as the program is told to write it: the home as text, `\` as
# `/` and `%` as `%%`.
function Get-SqExpectedSwimcoachAliasRest {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Alias)
  $leaseDir = Get-CcLeaseDir $Lab $Id
  $key = (Join-Path $leaseDir 'id_ed25519').Replace('\', '/').Replace('%', '%%')
  $cert = (Join-Path $leaseDir 'id_ed25519-cert.pub').Replace('\', '/').Replace('%', '%%')
  $known = (Join-Path $Lab.UserProfile '.agentspace\known_hosts').Replace('\', '/').Replace('%', '%%')
  $lines = @("Host $Alias", '  User ubuntu', "  IdentityFile `"$key`"", "  CertificateFile `"$cert`"", '  IdentitiesOnly yes', '  HostKeyAlias agentspace-host.swimcoach',
    "  UserKnownHostsFile `"$known`"", '  StrictHostKeyChecking yes', "  ProxyCommand $($script:CcProxy.Replace('%', '%%'))", '  ServerAliveInterval 30', '  ServerAliveCountMax 4',
    '  RemoteForward 127.0.0.1:8811 127.0.0.1:8811', '  RemoteForward 127.0.0.1:53147 127.0.0.1:53147')
  return (($lines -join "`n") + "`n")
}

# The problems with a swimcoach lease's alias file for a ready lease document: it exists, is UTF-8 with no
# byte order mark and no CR, starts with the owner mark naming the lease, and every other byte is the block
# above. Never quotes the file.
function Get-SqSwimcoachAliasProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run)
  $p = [System.Collections.Generic.List[string]]::new()
  $d = $Run.Json
  if ($d -isnot [hashtable] -or $d['state'] -cne 'ready') { $p.Add('There is no ready document to read the alias from'); return , $p }
  try {
    $id = [string]$d['id']
    $alias = [string]$d['ssh']['host_alias']
    $path = Get-CcAliasPath $Lab $alias
    $want = $script:SqUtf8.GetBytes((Get-SqExpectedSwimcoachAliasRest $Lab $id $alias))
  } catch { $p.Add('The document''s lease ID or alias does not match its pattern'); return , $p }
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { $p.Add('There is no alias file by the document''s alias'); return , $p }
  $bytes = [IO.File]::ReadAllBytes($path)
  if (Get-ConformanceHasBom $bytes) { $p.Add('The alias file starts with a byte order mark') }
  if ($bytes -contains 13) { $p.Add('The alias file holds a CR') }
  $nl = [Array]::IndexOf($bytes, [byte]10)
  if ($nl -lt 0) { $p.Add('The alias file holds no LF'); return , $p }
  $first = $script:SqUtf8.GetString($bytes, 0, $nl)
  if ($first -cnotmatch "\A# agentspace lease $([regex]::Escape($id)); [^\r\n]+\z") { $p.Add('The first line is not the owner mark naming the lease, a semicolon and a comment') }
  $rest = [byte[]]$bytes[($nl + 1)..($bytes.Length - 1)]
  if (-not [Linq.Enumerable]::SequenceEqual($rest, $want)) {
    $gl = @($script:SqUtf8.GetString($rest) -split "`n")
    $wl = @($script:SqUtf8.GetString($want) -split "`n")
    $at = 0
    while ($at -lt $gl.Count -and $at -lt $wl.Count -and $gl[$at] -ceq $wl[$at]) { $at++ }
    $p.Add("The lines after the owner mark are not the block state.md gives, first differing at its line $($at + 2)")
  }
  return , $p
}

$onReady = 'driver.md#on-a-ready-host'
$starting = 'driver.md#starting-a-provisioning-run'
$where = 'driver.md#where-it-places-a-lease'
# c9g.large is the type of xs and of s from v1.16 (D217 M1); the other types here are hosts' recorded types, larger in
# memory than their size's own, and meet what their vCPUs and memory meet.
$typeXs = 'c9g.large'
$typeSmall = 'm9g.large'
$typeMid = 'm9g.xlarge'
$typeXl = 'm9g.4xlarge'

# ---- Z5 -----------------------------------------------------------------------------------------------
function Test-SqZ5 {
  param([string]$Label, [string]$Type, [string]$Size)
  $sub = @{ Name = "Z5 ($onReady, row 6; $starting): $Label"; Type = $Type; Size = $Size }
  Use-PvLab -Name $sub.Name -Body {
    param($lab)
    $seed = @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $sub.Type))
    # Z5 exercises the resize up to 4xl, above the default project limit.
    Set-ConformanceListedElsewhere -ConformanceHome $lab -Name $script:SqProject -AllSizes
    Set-SqHosts $lab $seed
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $before = Get-CcNowSecond
    $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -Size $sub.Size -StandIn $standIn
    $after = Get-CcNowSecond
    $p = Get-SqPendingDocProblems -Run $run -Project $script:SqProject -Size $sub.Size
    foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
    foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'pending' -Size $sub.Size)) { $p.Add($x) }
    foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project $script:SqProject)) { $p.Add($x) }
    foreach ($x in (Get-SqNoTypeArgProblems -StandIn $standIn)) { $p.Add($x) }
    foreach ($x in (Get-SqGainProblems -Lab $lab -Seed $seed -Project $script:SqProject -Before $before -After $after)) { $p.Add($x) }
    $rec = Get-PvHostRecord $lab $script:SqProject
    if ($null -ne $rec) {
      if ($rec['state'] -cne 'ready') { $p.Add('The record''s state is not ready') }
      if ($rec['instance_type'] -cne $sub.Type) { $p.Add('The record''s instance_type changed') }
      if ($rec['instance_id'] -cne $script:SqInstanceId) { $p.Add('The record''s instance_id changed') }
    }
    return , $p
  }
}
Test-SqZ5 -Label 'With no live ready lease and a record ready at m9g.xlarge whose last_attempt_at is absent, create --size l answers pending with no expires_at, ssh or reasons and no lease folder or alias file, starts the stand-in once with exactly provision -Host <project>, and leaves the record ready with its instance_type and instance_id, gaining last_attempt_at within the run' -Type $typeMid -Size 'l'
Test-SqZ5 -Label 'The same for a record at m9g.4xlarge and create --size m, the host to be made smaller' -Type $typeXl -Size 'm'
Test-SqZ5 -Label 'With no live ready lease and a record ready at m9g.4xlarge, which does not meet 2xl, create --size 2xl answers pending and starts the stand-in once (D193 X1) (no plant: no plant of D193''s moves the order of the sizes)' -Type $typeXl -Size '2xl'
Test-SqZ5 -Label 'With no live ready lease and a record ready at m9g.8xlarge, which does not meet 4xl, create --size 4xl answers pending and starts the stand-in once (D206 G4d) (plant xs3-arm64-column-no-4xl)' -Type 'm9g.8xlarge' -Size '4xl'
Test-SqZ5 -Label 'With no live ready lease and a record ready at c9g.large, which does not meet m, create --size m answers pending and starts the stand-in once, as for any size the host does not meet (no plant: no plant lets 2 vCPUs meet 4)' -Type $typeXs -Size 'm'
Test-SqZ5 -Label 'With no live ready lease and a record ready at m9g.large, a larger host than xs, create --size xs answers pending and starts the stand-in once, the host to be made smaller (plant p12-xs-unsupported)' -Type $typeSmall -Size 'xs'

# ---- Z8 -----------------------------------------------------------------------------------------------
function Test-SqZ8 {
  param([string]$Label, [string]$Type, [bool]$Live, [string]$Size)
  $sub = @{ Name = "Z8 ($onReady, row 2): $Label"; Type = $Type; Live = $Live; Size = $Size }
  Use-PvLab -Name $sub.Name -Body {
    param($lab)
    $seed = @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $sub.Type))
    Set-SqHosts $lab $seed
    $liveId = ''
    $liveCanon = ''
    if ($sub.Live) {
      $liveLease = New-SqLease -Project $script:SqProject -State 'ready' -Size 'm'
      Set-SqLeases $lab @($liveLease)
      $liveId = [string]$liveLease['id']
      $liveCanon = ConvertTo-CcCanonical (Get-CcRecord $lab $liveId)
    }
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $askFor = $(if ($sub.Size) { $sub.Size } else { 'm' })
    $before = Get-CcNowSecond
    $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -Size $sub.Size -StandIn $standIn
    $after = Get-CcNowSecond
    $p = Get-SqPendingDocProblems -Run $run -Project $script:SqProject -Size $askFor
    foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
    foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'pending' -Size $askFor)) { $p.Add($x) }
    foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project $script:SqProject)) { $p.Add($x) }
    foreach ($x in (Get-SqNoTypeArgProblems -StandIn $standIn)) { $p.Add($x) }
    foreach ($x in (Get-SqGainProblems -Lab $lab -Seed $seed -Project $script:SqProject -Before $before -After $after)) { $p.Add($x) }
    $rec = Get-PvHostRecord $lab $script:SqProject
    if ($null -ne $rec) {
      if ($rec['state'] -cne 'ready') { $p.Add('The record''s state is not ready') }
      if ($sub.Type) { if ($rec['instance_type'] -cne $sub.Type) { $p.Add('The record''s instance_type changed') } }
      elseif ($rec.ContainsKey('instance_type')) { $p.Add('The record gained an instance_type') }
    }
    if ($sub.Live) { foreach ($x in (Get-SqRecordAsWasProblems -Lab $lab -Id $liveId -Canonical $liveCanon -What 'live ready lease')) { $p.Add($x) } }
    return , $p
  }
}
foreach ($t in @(@{ Type = ''; Text = 'with no instance_type' }, @{ Type = 'm9g.24xlarge'; Text = 'at m9g.24xlarge, a type the map does not hold' })) {
  Test-SqZ8 -Label "A record ready $($t.Text), no live ready lease: create with --size m answers pending, never ready or unsatisfiable, starts the stand-in once, and the record stays ready, keeping its type or none" -Type $t.Type -Live $false -Size ''
  Test-SqZ8 -Label "A record ready $($t.Text), with a live ready lease of the project: create with --size m answers pending, never unsatisfiable, starts the stand-in once, and leaves the live lease as it was" -Type $t.Type -Live $true -Size ''
  Test-SqZ8 -Label "A record ready $($t.Text), with a live ready lease of the project: create --size s answers pending, never unsatisfiable, starts the stand-in once, and leaves the live lease as it was" -Type $t.Type -Live $true -Size 's'
}

# The type xs has on linux/amd64 is not in linux/arm64's column, so on a linux/arm64 host it meets no size (pin P28).
Test-SqZ8 -Label 'A record ready at c8a.large, the type xs has on linux/amd64 and a type linux/arm64''s column does not hold, with a live ready lease of the project: create --size xs answers pending, never unsatisfiable or ready, starts the stand-in once, and leaves the live lease as it was (plant p12-xs-unsupported)' -Type 'c8a.large' -Live $true -Size 'xs'
Test-SqZ8 -Label 'A record ready at m9g.24xlarge, a type the map does not hold, with a live ready lease of the project: create --size xs answers pending, never unsatisfiable or ready, starts the stand-in once, and leaves the live lease as it was (plant p12-xs-unsupported)' -Type 'm9g.24xlarge' -Live $true -Size 'xs'
Test-SqZ8 -Label 'A record ready with no instance_type and a live ready lease of the project: create --size xs answers pending, never unsatisfiable or ready, starts the stand-in once, and leaves the live lease as it was (plant p12-xs-unsupported)' -Type '' -Live $true -Size 'xs'

# ---- Z9 -----------------------------------------------------------------------------------------------
function Test-SqZ9 {
  param([string]$Label, [string]$Type, [string]$Answer)
  $sub = @{ Name = "Z9 ($onReady, rows 2 and 3; driver.md#a-resizing-run): $Label"; Type = $Type; Answer = $Answer }
  Use-PvLab -Name $sub.Name -Body {
    param($lab)
    $seed = @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $sub.Type))
    Set-SqHosts $lab $seed
    # From v1.05 a record at the size asked for answers a first lease pending when no other live ready lease of the
    # project holds the host (D153 F1, D156 T4), so the ready answer is asked with the harness's holder lease; the
    # pending answer, a record with no instance_type (row 2), is pending whatever holds the host, and gets none.
    if ($sub.Answer -ceq 'ready') { [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $script:SqProject) }
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $lock = Open-PvLock -Lab $lab -Path (Get-PvProvisionLockPath $lab $script:SqProject)
    try {
      $hash = Get-PvHostsHash $lab
      $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -StandIn $standIn
      if ($sub.Answer -ceq 'pending') {
        $p = Get-SqPendingDocProblems -Run $run -Project $script:SqProject -Size 'm'
        foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
        foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'pending' -Size 'm')) { $p.Add($x) }
      } else {
        $p = Get-SqReadyDocProblems -Run $run -Project $script:SqProject -Size 'm'
        foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'ready' -Size 'm')) { $p.Add($x) }
      }
      foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
      foreach ($x in (Get-SqRegistryAsWasProblems -Lab $lab -Hash $hash)) { $p.Add($x) }
    } finally { try { $lock.Dispose() } catch { } }
    return , $p
  }
}
Test-SqZ9 -Label 'With the project''s provision.lock held and no live ready lease, a record ready with no instance_type, as a run''s deploy step leaves it: create with --size m answers pending, starts nothing, since no run is due while the lock is held, and leaves the registry as it was' -Type '' -Answer 'pending'
Test-SqZ9 -Label 'With the project''s provision.lock held and no live ready lease, a record ready at m9g.xlarge, as the read-back leaves it: create with --size m answers ready, starts nothing and leaves the registry as it was' -Type $typeMid -Answer 'ready'

# ---- Z10 ----------------------------------------------------------------------------------------------
Use-PvLab -Name "Z10 ($starting, steps 2 and 4; driver.md#check_pending): With a record ready at m9g.xlarge whose last_attempt_at is under 5 minutes old, create --size l answers pending, starts nothing and leaves the registry as it was; a get of that lease once last_attempt_at is 5 minutes or more old starts the stand-in once with exactly provision -Host <project>" -Body {
  param($lab)
  $seed = @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $typeMid -LastAttemptAt (Get-PvAgo 120)))
  Set-SqHosts $lab $seed
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $hash = Get-PvHostsHash $lab
  $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -Size 'l' -StandIn $standIn
  $p = Get-SqPendingDocProblems -Run $run -Project $script:SqProject -Size 'l'
  foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
  foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'pending' -Size 'l')) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  foreach ($x in (Get-SqRegistryAsWasProblems -Lab $lab -Hash $hash)) { $p.Add($x) }
  if ($run.Json -isnot [hashtable]) { return , $p }
  # The check sets last_attempt_at 6 minutes before now, and a get of the lease asks check_pending.
  $seed = @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $typeMid -LastAttemptAt (Get-PvAgo 360)))
  Set-SqHosts $lab $seed
  $before = Get-CcNowSecond
  $get = Invoke-PvLease -Lab $lab -Arguments @('get', [string]$run.Json['id']) -StandIn $standIn
  $after = Get-CcNowSecond
  foreach ($x in (Get-SqPendingDocProblems -Run $get -Project $script:SqProject -Size 'l')) { $p.Add("get: $x") }
  foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project $script:SqProject)) { $p.Add($x) }
  foreach ($x in (Get-SqNoTypeArgProblems -StandIn $standIn)) { $p.Add($x) }
  foreach ($x in (Get-SqGainProblems -Lab $lab -Seed $seed -Project $script:SqProject -Before $before -After $after)) { $p.Add("get: $x") }
  return , $p
}

# ---- Z12 ----------------------------------------------------------------------------------------------
Use-PvLab -Name "Z12 ($onReady, row 3; driver.md#what-is-true-of-todays-box): With hosts.json holding swimcoach's record ready at m9g.xlarge, a create for swimcoach with --size m beside the harness's holder lease alone answers ready with its host's alias bytes, starts nothing and leaves the registry as it was" -Body {
  param($lab)
  Set-SqHosts $lab @((New-SqSwimcoach $typeMid))
  # From v1.05 the harness's holder lease holds the host (D153 F1, D156 T4), so the first create is still ready at once.
  [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'swimcoach')
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $hash = Get-PvHostsHash $lab
  $run = Invoke-SqCreate -Lab $lab -Project 'swimcoach' -StandIn $standIn
  $p = Get-SqReadyDocProblems -Run $run -Project 'swimcoach' -Size 'm'
  foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'ready' -Size 'm')) { $p.Add($x) }
  foreach ($x in (Get-SqSwimcoachAliasProblems -Lab $lab -Run $run)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  foreach ($x in (Get-SqRegistryAsWasProblems -Lab $lab -Hash $hash)) { $p.Add($x) }
  return , $p
}
Use-PvLab -Name "Z12 ($onReady, row 6; $starting): With swimcoach's record ready at m9g.xlarge, a create for swimcoach with --size l answers pending and starts the stand-in once with exactly provision -Host swimcoach, the record gaining last_attempt_at only" -Body {
  param($lab)
  $seed = @((New-SqSwimcoach $typeMid))
  Set-SqHosts $lab $seed
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $before = Get-CcNowSecond
  $run = Invoke-SqCreate -Lab $lab -Project 'swimcoach' -Size 'l' -StandIn $standIn
  $after = Get-CcNowSecond
  $p = Get-SqPendingDocProblems -Run $run -Project 'swimcoach' -Size 'l'
  foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
  foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'pending' -Size 'l')) { $p.Add($x) }
  foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project 'swimcoach')) { $p.Add($x) }
  foreach ($x in (Get-SqNoTypeArgProblems -StandIn $standIn)) { $p.Add($x) }
  foreach ($x in (Get-SqGainProblems -Lab $lab -Seed $seed -Project 'swimcoach' -Before $before -After $after)) { $p.Add($x) }
  return , $p
}

# ---- Z14 ----------------------------------------------------------------------------------------------
function Test-SqZ14 {
  param([string]$Attempt, [bool]$Live, [string]$Size, [string]$PendingSize = 'l', [string]$Tag = '')
  $when = switch ($Attempt) { 'absent' { 'whose last_attempt_at is absent' } 'old' { 'whose last_attempt_at is 6 minutes old' } default { 'whose last_attempt_at is 1 minute old' } }
  $startText = $(if ($Attempt -ceq 'recent') { 'starts nothing and leaves the registry as it was' } else { 'starts the stand-in once and sets last_attempt_at to now, the record staying ready' })
  $sizeText = $(if ($Size) { "create --size $Size" } else { 'create with --size m' })
  $liveText = $(if ($Live) { 'with' } else { 'without' })
  $sub = @{ Name = "Z14 ($onReady, row 1; pin P27): With a record ready at m9g.xlarge $when and a stored pending lease of the project at $PendingSize, $liveText a live ready lease of the project, $sizeText answers pending, leaves the pending record as it was and $startText$Tag"; PendingSize = $PendingSize; Attempt = $Attempt; Live = $Live; Size = $Size }
  Use-PvLab -Name $sub.Name -Body {
    param($lab)
    $last = switch ($sub.Attempt) { 'absent' { '' } 'old' { Get-PvAgo 360 } default { Get-PvAgo 60 } }
    $seed = @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $typeMid -LastAttemptAt $last))
    Set-SqHosts $lab $seed
    $pending = New-SqLease -Project $script:SqProject -State 'pending' -Size $sub.PendingSize -Driver 'ec2'
    $records = @($pending)
    if ($sub.Live) { $records += (New-SqLease -Project $script:SqProject -State 'ready' -Size 'm') }
    Set-SqLeases $lab $records
    $pendingId = [string]$pending['id']
    $pendingCanon = ConvertTo-CcCanonical (Get-CcRecord $lab $pendingId)
    $liveId = ''
    $liveCanon = ''
    if ($sub.Live) {
      $liveId = [string]$records[1]['id']
      $liveCanon = ConvertTo-CcCanonical (Get-CcRecord $lab $liveId)
    }
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $hash = Get-PvHostsHash $lab
    $askFor = $(if ($sub.Size) { $sub.Size } else { 'm' })
    $before = Get-CcNowSecond
    $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -Size $sub.Size -StandIn $standIn
    $after = Get-CcNowSecond
    $p = Get-SqPendingDocProblems -Run $run -Project $script:SqProject -Size $askFor
    foreach ($x in (Get-PvLeaseFilesProblems -Lab $lab)) { $p.Add($x) }
    foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'pending' -Size $askFor)) { $p.Add($x) }
    foreach ($x in (Get-SqRecordAsWasProblems -Lab $lab -Id $pendingId -Canonical $pendingCanon -What 'pending')) { $p.Add($x) }
    if ($sub.Live) { foreach ($x in (Get-SqRecordAsWasProblems -Lab $lab -Id $liveId -Canonical $liveCanon -What 'live ready lease')) { $p.Add($x) } }
    if ($sub.Attempt -ceq 'recent') {
      foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
      foreach ($x in (Get-SqRegistryAsWasProblems -Lab $lab -Hash $hash)) { $p.Add($x) }
    } else {
      foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project $script:SqProject)) { $p.Add($x) }
      foreach ($x in (Get-SqNoTypeArgProblems -StandIn $standIn)) { $p.Add($x) }
      foreach ($x in (Get-SqGainProblems -Lab $lab -Seed $seed -Project $script:SqProject -Before $before -After $after)) { $p.Add($x) }
    }
    return , $p
  }
}
foreach ($attempt in 'absent', 'old', 'recent') {
  foreach ($live in $false, $true) {
    foreach ($size in '', 's') { Test-SqZ14 -Attempt $attempt -Live $live -Size $size }
  }
}
# A stored pending lease at xs is one a run would place, since xs is in SIZES with a type on linux/arm64 (driver.md, "On a ready host", row 1).
Test-SqZ14 -Attempt 'absent' -Live $false -Size '' -PendingSize 'xs' -Tag ' (plant p12-xs-unsupported)'
Test-SqZ14 -Attempt 'recent' -Live $true -Size 's' -PendingSize 'xs' -Tag ' (plant p12-xs-unsupported)'

# A stored pending record of the project that a run would not place does not hold the project's leases.
function Test-SqZ14Other {
  param([string]$Label, [string]$Size, [string]$Driver)
  $sub = @{ Name = "Z14 ($onReady, row 1; pin P20): $Label"; Size = $Size; Driver = $Driver }
  Use-PvLab -Name $sub.Name -Body {
    param($lab)
    Set-SqHosts $lab @((New-SqSwimcoach $typeMid), (New-SqRecord -Project $script:SqProject -InstanceId $script:SqInstanceId -InstanceType $typeMid))
    $pending = New-SqLease -Project $script:SqProject -State 'pending' -Size $sub.Size -Driver $sub.Driver
    Set-SqLeases $lab @($pending)
    # From v1.05 the harness's holder lease holds the host (D153 F1, D156 T4), so the create is still ready at once.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $script:SqProject)
    $pendingId = [string]$pending['id']
    $pendingCanon = ConvertTo-CcCanonical (Get-CcRecord $lab $pendingId)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $hash = Get-PvHostsHash $lab
    $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -StandIn $standIn
    $p = Get-SqReadyDocProblems -Run $run -Project $script:SqProject -Size 'm'
    foreach ($x in (Get-SqStoredProblems -Lab $lab -Run $run -State 'ready' -Size 'm')) { $p.Add($x) }
    foreach ($x in (Get-SqRecordAsWasProblems -Lab $lab -Id $pendingId -Canonical $pendingCanon -What 'pending')) { $p.Add($x) }
    foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
    foreach ($x in (Get-SqRegistryAsWasProblems -Lab $lab -Hash $hash)) { $p.Add($x) }
    return , $p
  }
}
Test-SqZ14Other -Label 'A stored pending record of the project with a size outside SIZES (xxl) and the EC2 driver''s name, alone: create with --size m answers ready, starts nothing and leaves the pending record as it was' -Size 'xxl' -Driver 'ec2'
Test-SqZ14Other -Label 'A stored pending record of the project at l with another driver, alone: create with --size m answers ready, starts nothing and leaves the pending record as it was' -Size 'l' -Driver 'zq-conformance-driver-x9'
Test-SqZ14Other -Label 'A stored pending record of the project at l with no driver, alone: create with --size m answers ready, starts nothing and leaves the pending record as it was' -Size 'l' -Driver ''

# ---- Z15 ----------------------------------------------------------------------------------------------
# A missing file reads as a registry with no records (D128, which ends D45's seed and its implied type), so
# swimcoach has no host and, with no entry in the project list, is a project agentspace does not know, at any
# size (v1.13, D191 U1).
foreach ($sizeCase in @(@('--size m', ''), @('--size l', 'l'))) {
  $sizeWords = $sizeCase[0]
  $sizeArg = $sizeCase[1]
  Use-PvLab -Name "Z15 ($where, D128): With no hosts.json, a create for swimcoach with $sizeWords fails with unknown_project, records nothing, starts nothing, makes no lease folder and leaves hosts.json absent (plant R3-missing-file-is-empty)" -Body ({
    param($lab)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $run = if ($sizeArg) { Invoke-SqCreate -Lab $lab -Project 'swimcoach' -Size $sizeArg -StandIn $standIn } else { Invoke-SqCreate -Lab $lab -Project 'swimcoach' -StandIn $standIn }
    $p = Get-ConformanceUnknownProjectProblems -Run $run -Project 'swimcoach'
    foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
    foreach ($x in (Get-PvNothingRecordedProblems -Lab $lab)) { $p.Add($x) }
    if (Test-Path -LiteralPath (Get-PvHostsPath $lab)) { $p.Add('hosts.json was made') }
    return , $p
  }.GetNewClosure())
}

# ---- Z16 ----------------------------------------------------------------------------------------------
Use-PvLab -Name "Z16 ($where, D128; $starting, step 4): With no hosts.json and a projects.json listing the project, and swimcoach for linux/amd64 alone, a create with --size m answers pending and starts the stand-in once, leaving a hosts.json that validates and holds the project's new creating record alone, with no other record; then a create for swimcoach with --size m answers unsatisfiable with no_capacity, starts nothing more and leaves hosts.json as it was (plant R3-missing-file-is-empty)" -Body {
  param($lab)
  # One list for both projects, in one write: the case's project, approved for linux/arm64, and swimcoach, listed for
  # linux/amd64 alone, so it is known to agentspace (v1.13) and, with no record, has no capacity.
  $list = '{"version":0,"projects":[{"name":"' + $script:SqProject + '","approved":"2026-11-20"},{"name":"swimcoach","approved":"2026-11-20","platforms":[{"platform":"linux/amd64","approved":"2026-11-20"}]}]}'
  if (-not (Test-ConformanceSchema -Json $list -Schema 'state/projects.state.schema.json')) { throw 'The case wrote a projects.json that does not validate against its schema.' }
  Write-PvText -Lab $lab -Path (Get-PvProjectsPath $lab) -Text ($list + "`n")
  $first = New-PvStandIn -Lab $lab -Name 'run1'
  $second = New-PvStandIn -Lab $lab -Name 'run2'
  $before = Get-CcNowSecond
  $run = Invoke-SqCreate -Lab $lab -Project $script:SqProject -StandIn $first
  $after = Get-CcNowSecond
  $p = Get-SqPendingDocProblems -Run $run -Project $script:SqProject -Size 'm'
  foreach ($x in (Get-PvStartedOnceProblems -StandIn $first -Project $script:SqProject)) { $p.Add("First create:$x") }
  foreach ($x in (Get-PvHostsFileProblems -Lab $lab)) { $p.Add("First create:$x") }
  $rec = Get-PvHostRecord $lab $script:SqProject
  $t1 = ''
  if ($null -eq $rec) { $p.Add('First create:hosts.json holds no record for the project') }
  else {
    $t1 = [string]$rec['last_attempt_at']
    if (-not (Test-PvTimeBetween -Time $t1 -Before $before -After $after)) { $p.Add('First create:last_attempt_at is not within the command''s run') }
    $want = New-PvHostsText -NoSwimcoach -Records @((New-PvHostRecord -Project $script:SqProject -State 'creating' -LastAttemptAt $t1))
    foreach ($x in (Get-PvHostsTextProblems -Lab $lab -Expected $want)) { $p.Add("First create:$x") }
  }
  if ($null -ne (Get-PvHostRecord $lab 'swimcoach')) { $p.Add('First create:hosts.json holds a record for swimcoach, which only a person''s provision adds') }
  $hostsBefore = [IO.File]::ReadAllBytes((Get-PvHostsPath $lab))
  $swim = Invoke-SqCreate -Lab $lab -Project 'swimcoach' -StandIn $second
  foreach ($x in (Get-PvUnsatisfiableDocProblems -Run $swim -Project 'swimcoach' -Codes @('no_capacity'))) { $p.Add("swimcoach create: $x") }
  foreach ($x in (Get-PvNoStartProblems -StandIn $second)) { $p.Add("swimcoach create: $x") }
  foreach ($x in (Get-PvStartedOnceProblems -StandIn $first -Project $script:SqProject)) { $p.Add("The first stand-in: $x") }
  if ([Convert]::ToBase64String($hostsBefore) -cne [Convert]::ToBase64String([IO.File]::ReadAllBytes((Get-PvHostsPath $lab)))) { $p.Add('swimcoach create: hosts.json was changed') }
  return , $p
}

# ---- Z17 ----------------------------------------------------------------------------------------------
# swimcoach is an ordinary project (D128): once its entry is in the project list, a create for it answers pending and
# starts the provision run, and the record a writer adds for its linux/arm64 host has D91's stack for its key, as any
# project's has.
Use-PvLab -Name "Z17 ($where, D128; $starting, step 4): With no hosts.json and a projects.json listing swimcoach, a create for swimcoach with --size m answers pending and starts the stand-in once with exactly provision -Host swimcoach, leaving a hosts.json that validates and holds swimcoach's new creating record alone, whose stack is agentspace-host-swimcoach" -Body {
  param($lab)
  Set-PvProjects -Lab $lab -Names @('swimcoach')
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-SqCreate -Lab $lab -Project 'swimcoach' -StandIn $standIn
  $p = Get-SqPendingDocProblems -Run $run -Project 'swimcoach' -Size 'm'
  foreach ($x in (Get-PvStartedOnceProblems -StandIn $standIn -Project 'swimcoach')) { $p.Add($x) }
  foreach ($x in (Get-PvHostsFileProblems -Lab $lab)) { $p.Add($x) }
  $rec = Get-PvHostRecord $lab 'swimcoach'
  if ($null -eq $rec) { $p.Add('hosts.json holds no record for swimcoach') }
  else {
    if ($rec['stack'] -cne 'agentspace-host-swimcoach') { $p.Add('The record''s stack is not agentspace-host-swimcoach') }
    if ($rec['state'] -cne 'creating') { $p.Add('The record''s state is not creating') }
  }
  $doc = ConvertFrom-CcJson ([IO.File]::ReadAllText((Get-PvHostsPath $lab)))
  if ($doc -isnot [hashtable] -or @($doc['hosts']).Count -ne 1) { $p.Add('hosts.json does not hold one record alone') }
  return , $p
}

Exit-ConformanceRun
