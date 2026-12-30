#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `provision`'s answer to its leases when the creating deploy of step 4 finds no zone for the
# host (docs/operator.md, "provision", step 4.4, "Its log"; "deploy", "Where a new host goes", the part "No zone:
# no stack is made"; docs/driver.md, "Unsatisfiable requests"; docs/state.md, "The lease state file"), run through
# the test seam. D183 Z2 (the zone choice answers a lease whose type no zone offers with `unsatisfiable`, and makes
# no stack), D184 L3, and the architect's ruling A of 2026-12-18 for card #0495 (E1.11-T01-S03): the operator-lane
# case that shows it end to end. Its sibling, test-unmet-host-deploy-zone.ps1, shows the zone choice of a person's
# `deploy`; this file shows what a provisioning run does to its leases when that choice finds no zone.
#
# A build older than this story's fails every result: it reads nothing of `regions.json`, so its creating deploy
# never finds "no zone", makes the stack, and answers no lease `unsatisfiable`. A v1.11 build MUST pass every
# result line.
#
# What it does: each scenario makes its own throwaway home with the stand-ins of
# conformance/operator/host-provision-common.ps1, seeds a `creating` record of the project `agentspace`, a lease state
# file of `pending` leases, the home's project list and public key, and a regions.json whose network lists three
# zones with a made-up subnet each. The stand-in `aws` answers the existence check "no such stack" and the one
# offerings read: every zone offers the platform's whole ladder but the type of the lease sized `l`, m9g.2xlarge.
# It then runs `provision -Host agentspace`. The stand-in `ssh` and `scp` are tripwires that fail and are logged, and
# no answer is made up for any call the spec says is not made, so a run that goes past the refusal fails its results
# on the calls and the log alike.
#
# The scenarios (each result's name begins with its letter):
#   A. One pending lease sized `l`, current region us-east-2: the lease is answered `unsatisfiable` with exactly one
#      reason, code `no_capacity`, the message of docs/driver.md ("No capacity for project '<project>' at size
#      '<size>': no zone of agentspace's current region offers it."), and only its `state` and `reasons` change; the
#      calls are the existence check and the offerings read, with no hosts read, no image read, no
#      `cloudformation deploy`, no ssm, ssh or scp call, and after the run one more read of the stack, since no live lease
#      is left and the end of a run stops a host that no lease wants (D252 A9), which finds no stack; the log holds `run begun`, `place refused lease=<id>` and
#      `deploy failed type=m9g.2xlarge reason=<the no-zone message>` in that order, exactly as provision.rs writes
#      them; the run exits 1 with the no-zone message last; the host record is `failed` and holds no instance.
#   B. Two pending leases, one sized `l` whose type no zone offers and one sized `s` whose type some zone offers,
#      and a pending lease of another project sized `l`: only the `l` lease is refused, the `s` lease and the other
#      project's stay as they were, byte for byte. A later run with an offerings answer that holds nothing sizes by
#      the lease still pending, refuses it too, and leaves the lease it refused before exactly as that run left it,
#      so a refused lease is never tried again (the architect's ruling A).
#   C. As A with us-east-2's network and us-east-1 current, a network listed for it: the existence check names the
#      record's region, us-east-2, the offerings read names the current one, us-east-1, and the messages say so.
#
# Each result's name ends in `(plants zn<k>-<name>, ...)`, naming each plant of
# conformance/operator/plants/patches/zn<k>.patch that it MUST fail under, or in `(no plant: <why>)`. zn11-refuse-none
# and zn12-refuse-all are this file's own plants, both edits of the driver's refusal: the first makes it answer no lease,
# the second makes it answer every pending lease of the host's project, whatever the zones offer.
#
# The form of regions.json is story S02's (#0494), and Write-ZoneRegions writes it in the pinned shape
# `{ version, current, networks: [ { region, vpc, subnets: [ { zone, subnet } ] } ] }`, as
# test-unmet-host-deploy-zone.ps1 does.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`,
# `scp` and `go`. The key is made up, and so is every ID, built from parts so that no source line holds one whole,
# lease IDs in the made-up family of test-unmet-host-provision-place.ps1. No real hosts.json, regions.json,
# stack-parameters.json or leases.json is read or written: each is the throwaway home's own. A failure reason never
# quotes the program's output, an ID or a path.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-provision-zone.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$stack = 'agentspace-host-agentspace'
$oldTime = '2026-01-01T00:00:00Z'
$idL = '11111111-1111-4111-8111-111111111111'
$idS = '22222222-2222-4222-8222-222222222222'
$idOther = '33333333-3333-4333-8333-333333333333'
# linux/arm64's ladder, the column's C types and then the M and R types (D217 M2; the story's pin P5), and the types of
# the sizes the leases ask: `l` is c9g.2xlarge, `s` c9g.large, and `l` with 32 GiB m9g.2xlarge. The one place this file
# restates them.
$ladder = @('c9g.large', 'c9g.xlarge', 'c9g.2xlarge', 'c9g.4xlarge', 'c9g.8xlarge', 'c9g.16xlarge', 'm9g.large', 'm9g.xlarge', 'm9g.2xlarge', 'm9g.4xlarge', 'm9g.8xlarge', 'm9g.16xlarge', 'r9g.large', 'r9g.xlarge', 'r9g.2xlarge', 'r9g.4xlarge', 'r9g.8xlarge', 'r9g.16xlarge')
$typeL = 'c9g.2xlarge'
$typeS = 'c9g.large'
$typeLarger = 'm9g.2xlarge'

# ---- Made-up identifiers, in AWS's shapes, built from parts so that no line holds one whole ----
function New-ZpId([string]$Prefix, [string]$Tail) { $Prefix + '-' + $Tail }
$zpVpc = @{ 'us-east-2' = (New-ZpId 'vpc' '0a0a0a0a0a0a0a0a2'); 'us-east-1' = (New-ZpId 'vpc' '0a0a0a0a0a0a0a0a1') }
$zpSubnets = @{
  'us-east-2a' = (New-ZpId 'subnet' '0b0b0b0b0b0b0b0a2'); 'us-east-2b' = (New-ZpId 'subnet' '0b0b0b0b0b0b0b0b2')
  'us-east-2c' = (New-ZpId 'subnet' '0b0b0b0b0b0b0b0c2')
  'us-east-1a' = (New-ZpId 'subnet' '0b0b0b0b0b0b0b0a1'); 'us-east-1b' = (New-ZpId 'subnet' '0b0b0b0b0b0b0b0b1')
  'us-east-1c' = (New-ZpId 'subnet' '0b0b0b0b0b0b0b0c1')
}

# ---- The files a scenario seeds ----
# regions.json, in story S02's pinned form (#0494): one network, for $Region, over the three zones named.
function Write-ZoneRegions($H, [string]$Current, [string]$Region, [string[]]$Zones) {
  $subnets = @(foreach ($z in $Zones) { [ordered]@{ zone = $z; subnet = $zpSubnets[$z] } })
  $doc = [ordered]@{ version = 0; current = $Current; networks = @([ordered]@{ region = $Region; vpc = $zpVpc[$Region]; subnets = $subnets }) }
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace/regions.json') -Text ((ConvertTo-Json -Compress -Depth 8 -InputObject $doc) + "`n")
}
# One lease of `linux/arm64` as `create` writes a pending one, of the size and the project given, and with -Memory its
# memory_gib.
function New-ZpLease([string]$Id, [string]$Size, [string]$Project = 'agentspace', [int]$Memory = 0) {
  $r = New-HpLeaseRecord -Id $Id -Project $Project
  $r['size'] = $Size
  if ($Memory -gt 0) { $r['memory_gib'] = $Memory }
  $r
}
# The offerings answer, in the JSON the AWS CLI prints: every zone of $Zones offers every type of $Types.
function New-ZpOfferings([string[]]$Zones, [string[]]$Types) {
  $items = @(foreach ($z in $Zones) { foreach ($t in $Types) { [ordered]@{ InstanceType = $t; LocationType = 'availability-zone'; Location = $z } } })
  ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = $items })
}
# The scenario's AWS answers: no stack, and the one offerings read. No other call has an answer made up for it.
function Set-ZpScenario($H, $S, [string]$OfferingsDoc) {
  $aws = @{ 'cloudformation describe-stacks' = @((New-HpNoStack $stack)); 'ec2 describe-instance-type-offerings' = @((New-HpStep $OfferingsDoc)) }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @() }
}
# Seeds a scenario's home, and runs the first `provision`.
function Start-ZpScenario($H, $S, [string]$Current, [string[]]$Zones, $Leases, [string]$Lacked = $typeL) {
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'creating' '' $oldTime)))
  Set-HpLeases $H $Leases
  Write-ZoneRegions $H $Current $Current $Zones
  Set-ZpScenario $H $S (New-ZpOfferings $Zones @($ladder | Where-Object { $_ -cne $Lacked }))
}

# ---- What the spec writes ----
function Get-ZpMessage([string]$Region, [string]$Type) { "No zone of region '$Region' offers instance type '$Type'; no stack was made." }
function Get-ZpReason([string]$Project, [string]$Size) { "No capacity for project '$Project' at size '$Size': no zone of agentspace's current region offers it." }
function Get-ZpCallStack([string]$Region) { "cloudformation describe-stacks --region $Region --output json --stack-name $stack" }
function Get-ZpCallOfferings([string]$Region) {
  "ec2 describe-instance-type-offerings --region $Region --output json --location-type availability-zone --filters Name=instance-type,Values=$($ladder -join ',')"
}

# ---- Reading what the run left ----
# A record or a list as one comparable text: keys sorted, values as JSON.
function Format-ZpCanon($V) {
  if ($null -eq $V) { return 'null' }
  if ($V -is [System.Collections.IDictionary]) { return '{' + ((@($V.Keys | Sort-Object { [string]$_ } -CaseSensitive) | ForEach-Object { "`"$_`":" + (Format-ZpCanon $V[$_]) }) -join ',') + '}' }
  if ($V -is [System.Collections.IEnumerable] -and $V -isnot [string]) { return '[' + ((@($V) | ForEach-Object { Format-ZpCanon $_ }) -join ',') + ']' }
  ConvertTo-Json -InputObject $V -Compress
}
function Get-ZpLease($H, [string]$Id) {
  $all = Read-HpLeases $H
  if ($null -eq $all) { return $null }
  foreach ($r in $all) { if ($r['id'] -ceq $Id) { return $r } }
  $null
}
# A lease's reasons as a list: none when it holds no `reasons` member, never a list of one null.
function Get-ZpReasons($Lease) { if ($null -ne $Lease -and $Lease.ContainsKey('reasons') -and $null -ne $Lease['reasons']) { @($Lease['reasons']) } else { @() } }
# The calls as the spec writes them: each aws call's arguments joined by spaces, and ssh and scp as their kind.
function Get-ZpCallTexts($Calls) { @($Calls | ForEach-Object { if ($_['kind'] -eq 'aws') { @($_['a']) -join ' ' } else { [string]$_['kind'] } }) }

# The results that every scenario's first run gives, for its region and its seed. $Plants maps the result's part
# (exit, calls, lease, log, record) to its tag text.
function Test-ZpRefusal {
  param(
    [Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Letter, [Parameter(Mandatory)][string]$What,
    [Parameter(Mandatory)][string]$Region, [Parameter(Mandatory)][string]$Current, [Parameter(Mandatory)]$Seeds, [Parameter(Mandatory)][string]$RefusedId,
    [Parameter(Mandatory)][string]$RefusedSize, [Parameter(Mandatory)][hashtable]$Plants, [Parameter(Mandatory)][DateTime]$T0, [Parameter(Mandatory)][DateTime]$T1,
    # The type the run decides, and the refused lease's reason, when they are not the l lease's and the plain one's.
    [string]$Type = $typeL, [string]$Reason = '',
    # Another lease of the host is still pending, so the end of the run leaves the host alone.
    [switch]$StillWanted
  )
  if (-not $Reason) { $Reason = Get-ZpReason 'agentspace' $RefusedSize }
  $calls = @(Get-HpCalls $S)
  $log = Read-HpLog $H 'agentspace'
  $lines = Get-HpLines $Run.Stderr
  $message = Get-ZpMessage $Current $Type

  $p = New-HpProblems
  Add-HpRunProblems $p $Run 1
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $message") { $p.Add('The last line of stderr is not the no-zone message of the current region and the size asked') }
  Write-HpProblems "${Letter}: ${sec}: ${What}: exit 1 with the no-zone message last $($Plants.exit)" $p

  $p = New-HpProblems
  $want = @((Get-ZpCallStack $Region), (Get-ZpCallOfferings $Current))
  # With no live lease left the end of the run asks for the host's instance, to stop it, and finds no stack (D252 A9).
  if (-not $StillWanted) { $want += Get-ZpCallStack $Region }
  $got = Get-ZpCallTexts $calls
  if (($got -join "`n") -cne ($want -join "`n")) { $p.Add("The calls are not the existence check and the offerings read$(if (-not $StillWanted) { ', then the read of the stack for the stop,' }) alone ($($got.Count) calls, not $($want.Count), or one of them differs)") }
  Write-HpProblems "${Letter}: ${sec}: ${What}: the calls are the existence check in the record's region and the offerings read in the current one, and no hosts read, image read, cloudformation deploy, ssm, ssh or scp call is made $($Plants.calls)" $p

  $p = New-HpProblems
  $r = Get-ZpLease $H $RefusedId
  $seed = $Seeds[$RefusedId]
  if ($null -eq $r) { $p.Add('The lease record is gone') }
  else {
    if ($r['state'] -cne 'unsatisfiable') { $p.Add("The lease is '$($r['state'])', not unsatisfiable") }
    $reasons = @(Get-ZpReasons $r)
    if ($reasons.Count -ne 1) { $p.Add("The lease has $($reasons.Count) reasons, not exactly one") }
    else {
      if (@($reasons[0].Keys).Count -ne 2) { $p.Add('The reason holds a member besides code and message') }
      if ($reasons[0]['code'] -cne 'no_capacity') { $p.Add('The reason''s code is not no_capacity') }
      if ($reasons[0]['message'] -cne $Reason) { $p.Add('The reason''s message is not the spec''s, byte for byte') }
    }
    $changed = @($r.Keys | Where-Object { $_ -cnotin 'state', 'reasons' -and (Format-ZpCanon $r[$_]) -cne (Format-ZpCanon $seed[$_]) })
    $added = @($r.Keys | Where-Object { $_ -cnotin 'state', 'reasons' -and -not $seed.Contains($_) })
    $dropped = @($seed.Keys | Where-Object { -not $r.ContainsKey($_) })
    if ($changed.Count + $added.Count + $dropped.Count -gt 0) { $p.Add("A member besides state and reasons changed ($($changed.Count) changed, $($added.Count) added, $($dropped.Count) dropped)") }
  }
  Write-HpProblems "${Letter}: ${sec}: ${What}: the lease is answered unsatisfiable with exactly one reason, no_capacity, the driver's message for its project and size, and only state and reasons change $($Plants.lease)" $p

  $p = New-HpProblems
  $wantShape = 'run begun,place refused,deploy failed'
  if ((Get-HpLogShape $log) -cne $wantShape) { $p.Add("The log's lines are not: $wantShape") }
  else {
    if ($log.Lines[1].Rest -cne " lease=$RefusedId") { $p.Add('The place line is not place refused lease=<the refused lease''s id>') }
    $wantRest = " type=$Type reason=$message"
    if ($log.Lines[2].Rest -cne $wantRest) { $p.Add('The deploy line is not deploy failed type=<type> reason=<the no-zone message without its prefix>') }
    foreach ($l in $log.Lines) { if (-not (Test-HpTimeBetween $l.Time $T0 $T1)) { $p.Add("The $($l.Step) $($l.Outcome) line's time is not the time it was written"); break } }
  }
  Write-HpProblems "${Letter}: ${sec}: ${What}: the log holds run begun, place refused lease=<id> and deploy failed type=<type> reason=<message>, in that order, and no place done or place failed line (Its log) $($Plants.log)" $p

  $p = New-HpProblems
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec) { $p.Add('The record is gone') }
  else {
    if ($rec['state'] -cne 'failed') { $p.Add("The record's state is '$($rec['state'])', not failed") }
    if ($rec.ContainsKey('instance_id')) { $p.Add('The record holds an instance ID, though no stack was made') }
    if ($rec.ContainsKey('instance_type')) { $p.Add('The record holds an instance_type after a deploy that failed') }
    if ($rec['last_attempt_at'] -cne $oldTime -and -not (Test-HpTimeBetween $rec['last_attempt_at'] $T0 $T1)) { $p.Add('last_attempt_at is neither the seed''s nor the time of this run''s start') }
    if (@($rec.Keys | Where-Object { $_ -notin 'project', 'stack', 'state', 'instance_id', 'instance_type', 'last_attempt_at', 'region' }).Count -gt 0) { $p.Add('The record holds another member') }
  }
  $box = Get-HpRecord $H 'swimcoach'
  if ($null -eq $box -or $box['instance_id'] -cne $script:HpBoxId -or $box['state'] -cne 'ready') { $p.Add('swimcoach''s record changed') }
  if (-not (Test-HpFreeLock (Get-HpLockFile $H 'agentspace'))) { $p.Add('provision.lock is still held after the run ended') }
  if (@(Get-HpOperatorFolders $H).Count -ne 0) { $p.Add('A folder under operator/ was left after the failed run') }
  Write-HpProblems "${Letter}: ${sec}: ${What}: no stack was made, so the record is failed with no instance, swimcoach's record is as it was, provision.lock is released and the operator's own folder is removed (no plant: every plant ends the run at the same step, so the host record is left the same whether or not a lease is refused)" $p
}

# ---- Scenario A: one pending lease whose type no zone offers, us-east-2 ----
$zones2 = @('us-east-2a', 'us-east-2b', 'us-east-2c')
$zones1 = @('us-east-1a', 'us-east-1b', 'us-east-1c')
Invoke-HpInHome -Name "A: ${sec}: a creating run with one pending lease sized l and no zone offering c9g.2xlarge" -Body {
  param($h, $s)
  $seeds = @{ $idL = (New-ZpLease $idL 'l') }
  Start-ZpScenario $h $s 'us-east-2' $zones2 @($seeds[$idL])
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $t1 = [DateTime]::UtcNow
  Test-ZpRefusal -H $h -S $s -Run $r -Letter 'A' -What 'one pending lease sized l, current region us-east-2' -Region 'us-east-2' -Current 'us-east-2' -Seeds $seeds -RefusedId $idL -RefusedSize 'l' -T0 $t0 -T1 $t1 -Plants @{
    exit = '(plant zn5-count-no-zone)'
    calls = '(plants zn5-count-no-zone, zn11-refuse-none)'
    lease = '(plants zn5-count-no-zone, zn11-refuse-none)'
    log = '(plants zn5-count-no-zone, zn11-refuse-none)'
  }
}

# ---- Scenario B: two pending leases, one refused; a later run ----
Invoke-HpInHome -Name "B: ${sec}: a creating run with a pending lease sized l and one sized s, and no zone offering c9g.2xlarge" -Body {
  param($h, $s)
  $seeds = @{ $idL = (New-ZpLease $idL 'l'); $idS = (New-ZpLease $idS 's'); $idOther = (New-ZpLease $idOther 'l' 'other') }
  Start-ZpScenario $h $s 'us-east-2' $zones2 @($seeds[$idL], $seeds[$idS], $seeds[$idOther])
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $t1 = [DateTime]::UtcNow
  Test-ZpRefusal -H $h -S $s -Run $r -Letter 'B' -What 'pending leases sized l and s, current region us-east-2' -Region 'us-east-2' -Current 'us-east-2' -Seeds $seeds -RefusedId $idL -RefusedSize 'l' -T0 $t0 -T1 $t1 -StillWanted -Plants @{
    exit = '(plant zn5-count-no-zone)'
    calls = '(plants zn5-count-no-zone, zn12-refuse-all)'
    lease = '(plants zn5-count-no-zone, zn11-refuse-none)'
    log = '(plants zn5-count-no-zone, zn11-refuse-none, zn12-refuse-all)'
  }

  # The lease whose type some zone offers, and the other project's, stay as they were: only the l lease is refused.
  $p = New-HpProblems
  foreach ($pair in @(@('s', $idS), @('other project''s', $idOther))) {
    $now = Get-ZpLease $h $pair[1]
    if ($null -eq $now -or (Format-ZpCanon $now) -cne (Format-ZpCanon $seeds[$pair[1]])) { $p.Add("The $($pair[0]) lease's record changed") }
  }
  $now = Get-ZpLease $h $idS
  if ($null -ne $now -and $now['state'] -cne 'pending') { $p.Add('The s lease is not still pending') }
  Write-HpProblems "B: ${sec}: pending leases sized l and s, current region us-east-2: only the lease whose type no zone offers is refused, and the s lease and the other project's lease stay as they were, member for member (plant zn12-refuse-all)" $p

  # A later run: the refused lease is not pending, so the run sizes by the s lease alone, c9g.large, and an offerings
  # answer that holds nothing refuses that one too; the lease refused before is left exactly as the first run left it.
  $afterFirst = Format-ZpCanon (Get-ZpLease $h $idL)
  Set-ZpScenario $h $s (New-ZpOfferings @() @())
  $r2 = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $log = Read-HpLog $h 'agentspace'
  $lines = Get-HpLines $r2.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r2 1
  $msgS = Get-ZpMessage 'us-east-2' $typeS
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $msgS") { $p.Add('The last line of stderr is not the no-zone message for the s lease''s type') }
  $wantLast = @(" lease=$idS", " type=$typeS reason=$msgS")
  $tail = @($log.Lines | Select-Object -Last 3)
  if ($log.Lines.Count -ne 6 -or ((@($tail | ForEach-Object { "$($_.Step) $($_.Outcome)" })) -join ',') -cne 'run begun,place refused,deploy failed') { $p.Add('The second run''s lines are not run begun, place refused and deploy failed after the first run''s three') }
  elseif ($tail[1].Rest -cne $wantLast[0] -or $tail[2].Rest -cne $wantLast[1]) { $p.Add('The second run''s place line does not name the s lease, or its deploy line is not for the type c9g.large') }
  $got = Get-ZpCallTexts $calls
  $wantCalls = @((Get-ZpCallStack 'us-east-2'), "ec2 describe-instance-type-offerings --region us-east-2 --output json --location-type availability-zone --filters Name=instance-type,Values=$($ladder -join ',')", (Get-ZpCallStack 'us-east-2'))
  if (($got -join "`n") -cne ($wantCalls -join "`n")) { $p.Add('The second run''s calls are not the existence check and the offerings read, then the read of the stack for the stop of a host that no lease wants any more') }
  $s2 = Get-ZpLease $h $idS
  if ($null -eq $s2 -or $s2['state'] -cne 'unsatisfiable') { $p.Add('The s lease is not unsatisfiable after the second run') }
  elseif (@(Get-ZpReasons $s2).Count -ne 1 -or @(Get-ZpReasons $s2)[0]['code'] -cne 'no_capacity' -or @(Get-ZpReasons $s2)[0]['message'] -cne (Get-ZpReason 'agentspace' 's')) { $p.Add('The s lease''s reason is not exactly one no_capacity with the spec''s message for size s') }
  if ((Format-ZpCanon (Get-ZpLease $h $idL)) -cne $afterFirst) { $p.Add('The lease the first run refused was changed by the second run, which MUST NOT try it again') }
  $other = Get-ZpLease $h $idOther
  if ($null -eq $other -or (Format-ZpCanon $other) -cne (Format-ZpCanon $seeds[$idOther])) { $p.Add('The other project''s lease changed') }
  Write-HpProblems "B: ${sec}: a later run sizes by the lease still pending, refuses it when no zone offers its type, and never tries the lease an earlier run refused again (plants zn5-count-no-zone, zn11-refuse-none, zn12-refuse-all)" $p
}

# ---- Scenario C: the current region is us-east-1, which has a network ----
Invoke-HpInHome -Name "C: ${sec}: a creating run in current region us-east-1 with one pending lease sized l and no zone offering c9g.2xlarge" -Body {
  param($h, $s)
  $seeds = @{ $idL = (New-ZpLease $idL 'l') }
  Start-ZpScenario $h $s 'us-east-1' $zones1 @($seeds[$idL])
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $t1 = [DateTime]::UtcNow
  Test-ZpRefusal -H $h -S $s -Run $r -Letter 'C' -What 'one pending lease sized l, current region us-east-1' -Region 'us-east-2' -Current 'us-east-1' -Seeds $seeds -RefusedId $idL -RefusedSize 'l' -T0 $t0 -T1 $t1 -Plants @{
    exit = '(plants zn5-count-no-zone, zn9-create-default)'
    calls = '(plants zn5-count-no-zone, zn9-create-default, zn11-refuse-none)'
    lease = '(plants zn5-count-no-zone, zn9-create-default, zn11-refuse-none)'
    log = '(plants zn5-count-no-zone, zn9-create-default, zn11-refuse-none)'
  }
}

# ---- Scenarios D and E: a lease with memory (#0608; the story's pin P6) ----
# D: the l lease asks for 32 GiB, more than its size's own 16, so the run decides m9g.2xlarge, and the refusal names the
# memory. E: it asks for 16 GiB, its size's own, so the run decides c9g.2xlarge and the refusal is a plain lease's.
Invoke-HpInHome -Name "D: ${sec}: a creating run with one pending lease sized l with 32 GiB and no zone offering m9g.2xlarge" -Body {
  param($h, $s)
  $seeds = @{ $idL = (New-ZpLease $idL 'l' -Memory 32) }
  Start-ZpScenario $h $s 'us-east-2' $zones2 @($seeds[$idL]) -Lacked $typeLarger
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $t1 = [DateTime]::UtcNow
  Test-ZpRefusal -H $h -S $s -Run $r -Letter 'D' -What 'one pending lease sized l with 32 GiB' -Region 'us-east-2' -Current 'us-east-2' -Seeds $seeds -RefusedId $idL -RefusedSize 'l' -T0 $t0 -T1 $t1 -Type $typeLarger `
    -Reason "No capacity for project 'agentspace' at size 'l' with 32 GiB of memory: no zone of agentspace's current region offers it." -Plants @{
    exit = '(plant mm1-memory-not-met)'
    calls = '(plant mm5-ladder-column-only)'
    lease = '(plant mm1-memory-not-met)'
    log = '(plant mm1-memory-not-met)'
  }
}
Invoke-HpInHome -Name "E: ${sec}: a creating run with one pending lease sized l with 16 GiB and no zone offering c9g.2xlarge" -Body {
  param($h, $s)
  $seeds = @{ $idL = (New-ZpLease $idL 'l' -Memory 16) }
  Start-ZpScenario $h $s 'us-east-2' $zones2 @($seeds[$idL])
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $t1 = [DateTime]::UtcNow
  Test-ZpRefusal -H $h -S $s -Run $r -Letter 'E' -What 'one pending lease sized l with 16 GiB, its size''s own' -Region 'us-east-2' -Current 'us-east-2' -Seeds $seeds -RefusedId $idL -RefusedSize 'l' -T0 $t0 -T1 $t1 -Plants @{
    exit = '(no plant: the run decides the size''s own type, and no mm plant changes it)'
    calls = '(plant mm5-ladder-column-only)'
    lease = '(no plant: no mm plant changes a plain lease''s refusal)'
    log = '(no plant: the run decides the size''s own type, and no mm plant changes it)'
  }
}

Exit-ConformanceRun
