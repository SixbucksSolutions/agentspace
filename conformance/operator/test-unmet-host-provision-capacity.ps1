#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what `provision` does when AWS has no host of the asked type free, at a creation, a resize or
# a start (E1.15-T02-S06, card #0558; D206 W7; docs/operator.md, "provision"; docs/state.md, "The provisioning run's
# refused note" and "The provisioning run's log"), run through the test seam. The lease CLI's reading of the note is
# ..\lease-cli\test-setup-cause-notes.ps1.
#
# A build older than this story's fails every result that expects the cause `no-capacity`, a second zone or a removed
# stack. A build of the story MUST pass every result line.
#
# From #0542 (E1.16-T01-S02) a `delete-stack` that AWS refuses, after no capacity, ends the run with the cause
# `stack-refused`, one `deploy refused` line and the message of a refusal: case F-delete-fails expects that, so a build
# older than #0542 fails its two results. The other cases of a refusal are in test-unmet-host-provision-refused.ps1.
# The plants `sr9`, `sr16` and `sr18` that F-delete-fails names are in docs/conformance.md, "E1.16-T01-S02's cases and
# plants".
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1, seeds the
# project `agentspace`'s host record, a lease state file and, for a creation that lists a network, a regions.json
# whose us-east-2 network lists three zones with a made-up subnet each, and runs `provision`. The stand-in `aws`
# refuses `cloudformation deploy` or `ec2 start-instances`, and answers the stack's events with AWS's words. The GPU
# case uses gpu-host-common.ps1's `windows/amd64` seeds. No stack, instance or zone is real.
#
#   A. A creation whose first zone is full and whose second is not: the calls of the first try, the removal of its
#      stack by the stack's ID, the second try in the next zone, and a run that goes on to the end.
#   B. A creation with every zone full: the message, the calls, the log, the note, the lease and the record.
#   C and D. Which zones are candidates: a zone that offers the size alone is not tried after the zones that offer the
#      whole ladder are full, and where none offers the whole ladder each zone that offers the size is tried.
#   E. A creation with no network listed: one place to try, no zone name, and the stack removed.
#   F. A stack that is not this run's, or one whose read fails, is left and logged `deploy kept`, with operator.md's
#      reason word for word or the failed call's text; a `delete-stack` or wait that fails is logged `deploy
#      unremoved` with the call's text. Either way no further zone is tried. The run ends as a failed deploy, or, where
#      AWS refused the `delete-stack`, as a refused stack (#0542). A stack made under the name after the run's own was
#      removed ends it as a failed deploy too.
#   G. A resize.
#   H. A start, on a full run.
#   I. A quick start.
#   J. A creation at a GPU type, on `windows/amd64`.
#   K. A throttle leaves an empty review stack, its retry finds a full zone, and the zone AWS suggests works.
#   L. Clear an empty leftover stack and leave one whose identity, state or lack of resources is unconfirmed.
#   M. A later run reads offerings again and prefers a zone that was not full last time.
#
# Each result's name names the plants it MUST fail under (`nc<k>-<name>` or `cf<k>-<name>`), or ends in
# `(no plant: <why>)`. The plants are in docs/conformance.md, "E1.15-T02-S06's cases and plants".
#
# The stack's ID MUST NOT be logged or printed (D206 W7's design), so the results of A and B look for `:stack/`.
#
# SAFETY. As host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`, `scp` and
# `go`, and every write under the throwaway home. Every ID is made up, built from parts so that no source line holds
# one whole. A failure reason never quotes the program's output, an ID or a path.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-provision-capacity.ps1 [-Case <wildcard>]
# The wildcard is matched against a case's key, the letter and the word that -Case's caller reads below.
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'gpu-host-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$stack = 'agentspace-host-agentspace'
$leaseId = '11111111-1111-4111-8111-111111111111'
$heldId = '22222222-2222-4222-8222-222222222222'
$oldTime = '2026-01-01T00:00:00Z'
# linux/arm64's ladder, the column's C types and then the M and R types (D217 M2; the story's pin P5), and the types of
# the sizes the leases ask: `m` is c9g.xlarge, `l` c9g.2xlarge. A record's type is m9g.xlarge, the stack stand-in's own.
$ladder = @('c9g.large', 'c9g.xlarge', 'c9g.2xlarge', 'c9g.4xlarge', 'c9g.8xlarge', 'c9g.16xlarge', 'm9g.large', 'm9g.xlarge', 'm9g.2xlarge', 'm9g.4xlarge', 'm9g.8xlarge', 'm9g.16xlarge', 'r9g.large', 'r9g.xlarge', 'r9g.2xlarge', 'r9g.4xlarge', 'r9g.8xlarge', 'r9g.16xlarge')
$typeM = 'c9g.xlarge'
$typeL = 'c9g.2xlarge'
$zones = @('us-east-2a', 'us-east-2b', 'us-east-2c')
$deployFailed = 'Stack deploy failed; see the stack events in the console.'
$capStart = 'An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity'
$vcpuText = 'You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. Please visit http://aws.amazon.com/contact-us/ec2-request to request an adjustment to this limit.'
$vcpuStart = "An error occurred (VcpuLimitExceeded) when calling the StartInstances operation: $vcpuText"
# The reasons a stack's event gives for a launch that found no capacity: the three forms of the matcher.
$requestId = '(Service: Ec2, Status Code: 500, Request ID: 00000000-0000-0000-0000-000000000000)'
function Get-NcSufficient([string]$Type, [string]$Zone) {
  "We currently do not have sufficient $Type capacity in the Availability Zone you requested ($Zone). Our system will be working on provisioning additional capacity. $requestId"
}
$capCode = "Resource handler returned message: `"InsufficientInstanceCapacity $requestId`""
$capWords = "Resource handler returned message: `"Insufficient capacity. $requestId`""

function Get-Selected([string]$Key) { $Key -like $Case }

# ---- Made-up identifiers, in AWS's shapes ----
function New-NcId([string]$Prefix, [string]$Tail) { $Prefix + '-' + $Tail }
$ncVpc = New-NcId 'vpc' '0e0e0e0e0e0e0e0e2'
$ncSubnets = @{
  'us-east-2a' = (New-NcId 'subnet' '0f0f0f0f0f0f0f0a2'); 'us-east-2b' = (New-NcId 'subnet' '0f0f0f0f0f0f0f0b2')
  'us-east-2c' = (New-NcId 'subnet' '0f0f0f0f0f0f0f0c2')
}
# The ID of the stack of the try $N, of the name given: each try's stack is a new one.
function Get-NcStackId([int]$N, [string]$Name = $stack) {
  'arn:aws:cloudformation:us-east-2:' + ('0' * 12) + ':stack/' + $Name + '/00000000-0000-0000-0000-' + ('{0:d12}' -f $N)
}

# ---- The answers ----
# The events of one operation, newest first, stamped as the case runs: the run's own after now, an -Old one hours
# before it. $Begin is the status of the event that began it, `CREATE_IN_PROGRESS` or `UPDATE_IN_PROGRESS`.
# -RollbackFailed leaves the stack's newest own event UPDATE_ROLLBACK_FAILED.
function New-NcEvents {
  param([Parameter(Mandatory)][string]$StackId, [Parameter(Mandatory)][string]$Reason, [string]$Begin = 'CREATE_IN_PROGRESS', [switch]$Old, [switch]$JustBefore, [switch]$RollbackFailed, [string]$RollbackReason = 'Made up: the rollback could not start the instance.', [string]$Name = $stack)
  # -JustBefore is a time before the run starts its deploy, and within the 60 seconds a reason is told for.
  $at = if ($Old) { [DateTime]::UtcNow.AddHours(-6) } elseif ($JustBefore) { [DateTime]::UtcNow.AddSeconds(-1) } else { [DateTime]::UtcNow.AddMinutes(10) }
  $stamp = $at.ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
  $verb = if ($Begin -ceq 'CREATE_IN_PROGRESS') { 'CREATE' } else { 'UPDATE' }
  $rows = @()
  if ($RollbackFailed) {
    $rows += , @($true, 'UPDATE_ROLLBACK_FAILED', 'The following resource(s) failed to update: [Instance].')
    $rows += , @($false, 'UPDATE_FAILED', $RollbackReason)
    $rows += , @($true, 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].')
  } elseif ($verb -ceq 'CREATE') {
    $rows += , @($true, 'ROLLBACK_COMPLETE', '')
    $rows += , @($true, 'ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to create: [Instance].')
  } else {
    $rows += , @($true, 'UPDATE_ROLLBACK_COMPLETE', '')
    $rows += , @($true, 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].')
  }
  $rows += , @($false, "${verb}_FAILED", $Reason)
  $rows += , @($false, "${verb}_IN_PROGRESS", '')
  $rows += , @($true, $Begin, 'User Initiated')
  $events = @(foreach ($r in $rows) {
      $e = [ordered]@{
        StackId = $StackId; LogicalResourceId = $(if ($r[0]) { $Name } else { 'Instance' })
        PhysicalResourceId = $(if ($r[0]) { $StackId } else { 'made-up-instance' })
        ResourceType = $(if ($r[0]) { 'AWS::CloudFormation::Stack' } else { 'AWS::EC2::Instance' })
        ResourceStatus = $r[1]; Timestamp = $stamp
      }
      if ($r[2]) { $e['ResourceStatusReason'] = $r[2] }
      $e
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ StackEvents = $events })
}
# The answer of the read of a stack by its ID.
function New-NcById([string]$StackId, [string]$Status = 'ROLLBACK_COMPLETE', [string]$Name = $stack, [switch]$Old) {
  $offset = if ($Old) { -10 } else { 5 }
  $created = [DateTime]::UtcNow.AddMinutes($offset).ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'")
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Stacks = @([ordered]@{ StackId = $StackId; StackName = $Name; StackStatus = $Status; CreationTime = $created }) })
}
$ncEmptyResources = New-HpStep '{"StackResourceSummaries":[]}'
# AWS lists a deleted resource as DELETE_COMPLETE, and a live resource can appear alongside it.
function New-NcResources([string[]]$Statuses) {
  $items = @(for ($i = 0; $i -lt $Statuses.Count; $i++) {
      @{ LogicalResourceId = "FixtureResource$i"; ResourceType = 'AWS::EC2::Volume'; ResourceStatus = $Statuses[$i] }
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 5 -InputObject @{ StackResourceSummaries = $items })
}
# Every zone named offers the types given for it.
function New-NcOfferings([System.Collections.IDictionary]$Offered) {
  $items = @(foreach ($z in $Offered.Keys) { foreach ($t in $Offered[$z]) { [ordered]@{ InstanceType = $t; LocationType = 'availability-zone'; Location = $z } } })
  New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = $items }))
}
function Get-NcWholeOfferings {
  $o = [ordered]@{}
  foreach ($z in $zones) { $o[$z] = $ladder }
  New-NcOfferings $o
}
# One answer of `ec2 describe-instances` that serves every read a run makes of it: an instance in each zone named,
# each with a state, a type, a launch long ago and a zone. A count reads the zones, the start reads the first
# instance's state, and the read after no capacity reads the first instance's zone and type.
function New-NcInstances([string[]]$InZones, [string]$State = 'running', [string]$Type = $typeM) {
  $res = @(foreach ($z in $InZones) {
      [ordered]@{ Instances = @([ordered]@{ InstanceId = $script:HpHostId; State = [ordered]@{ Name = $State }; LaunchTime = '2020-01-01T00:00:00+00:00'; InstanceType = $Type; Placement = [ordered]@{ AvailabilityZone = $z } }) }
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Reservations = $res }))
}
function New-NcDenied([string]$Operation) { New-HpStep '' "An error occurred (AccessDenied) when calling the $Operation operation: conformance-marker-denied" 254 }
# AWS's own text of a refused or failed call MAY name the stack's ID. The log's reason holds the stack's name there.
function Get-NcDeniedText([string]$Operation, [string]$What) { "An error occurred (AccessDenied) when calling the $Operation operation: conformance-marker-denied for $What" }
function Get-NcWaitText([string]$What) { "Waiter StackDeleteComplete failed: Waiter encountered a terminal failure state for $What" }
# The text ends with a line feed, as the AWS CLI's does, so that the run's own lines start lines of their own.
function New-NcRefusedDeploy { New-HpStep '' "A made-up refusal of this deploy.`n" 255 }

# ---- The seeds ----
function Set-NcRegions($H) {
  $subnets = @(foreach ($z in $zones) { [ordered]@{ zone = $z; subnet = $ncSubnets[$z] } })
  $doc = [ordered]@{ version = 0; current = 'us-east-2'; networks = @([ordered]@{ region = 'us-east-2'; vpc = $ncVpc; subnets = $subnets }) }
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace/regions.json') -Text ((ConvertTo-Json -Compress -Depth 8 -InputObject $doc) + "`n")
}
function New-NcLease([string]$Size = 'm') { $r = New-HpLeaseRecord -Id $leaseId; $r['size'] = $Size; $r }
# A `ready` lease that holds the host, far from its end.
function New-NcHeldLease {
  $r = New-HpLeaseRecord -Id $heldId -State 'ready'
  $driver = $r['driver']
  $r.Remove('driver')
  $r['expires_at'] = '2099-01-01T00:00:00Z'
  $r['ssh'] = [ordered]@{ host_alias = 'agentspace-agentspace-22222222'; user = 'ubuntu' }
  $r['driver'] = $driver
  $r
}
# The host `agentspace` in $State, the leases, and a network unless -NoNetwork.
function Initialize-Nc {
  param($H, [string]$State = 'creating', $Leases, [switch]$NoNetwork)
  $id = if ($State -ceq 'ready') { $script:HpHostId } else { '' }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' $State $id $oldTime)))
  Set-HpLeases $H @($Leases)
  if (-not $NoNetwork) { Set-NcRegions $H }
}
function Set-NcScenario($H, $S, [hashtable]$Aws, [object[]]$Rules = @(), [string]$LockProject = 'agentspace') {
  Set-HpScenario -H $H -S $S -LockProject $LockProject -Scenario @{ aws = $Aws; rules = $Rules }
}
function Invoke-NcProvision($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 180 }

# ---- What the spec writes ----
function Join-NcZones([string[]]$Names) {
  if ($Names.Count -eq 0) { return "the host's zone" }
  if ($Names.Count -eq 1) { return $Names[0] }
  (($Names[0..($Names.Count - 2)] -join ', ') + ' and ' + $Names[-1])
}
function Get-NcMessage([string]$Type, [string[]]$Names) { "AWS has no $Type host free in $(Join-NcZones $Names); no stack was left." }
function Get-NcSentence([string]$Type, [string[]]$Names) {
  "This host's setup failed: no-capacity $Type$(if ($Names.Count -gt 0) { ' ' + ($Names -join ',') })."
}
$deploySentence = "This host's setup failed: deploy."
$startSentence = "This host's setup failed: start."

# ---- The calls, as texts with the region and the output form taken out ----
# `--region us-east-2` and `--output json` are dropped, so that a call reads the same wherever the program puts them;
# Add-NcRegionProblem checks that each call names the region.
function Get-NcText($Call) {
  if ($Call['kind'] -cne 'aws') { return [string]$Call['kind'] }
  $a = @($Call['a'])
  $out = [System.Collections.Generic.List[string]]::new()
  for ($i = 0; $i -lt $a.Count; $i++) {
    if ($a[$i] -cin '--region', '--output') { $i++; continue }
    $out.Add([string]$a[$i])
  }
  $out -join ' '
}
function Add-NcRegionProblem($P, $Calls) {
  foreach ($c in @($Calls | Where-Object { $_['kind'] -eq 'aws' })) {
    $a = @($c['a'])
    $i = [Array]::IndexOf($a, '--region')
    if ($i -lt 0 -or $i + 1 -ge $a.Count -or $a[$i + 1] -cne 'us-east-2') { $P.Add("A call, $(Get-HpCallName $c), does not name the region us-east-2"); return }
  }
}
function Get-NcNames($Calls) { (@($Calls | ForEach-Object { (Get-HpCallName $_) -replace '^aws ', '' })) -join ', ' }
$callStack = "cloudformation describe-stacks --stack-name $stack"
$callOfferings = "ec2 describe-instance-type-offerings --location-type availability-zone --filters Name=instance-type,Values=$($ladder -join ',')"
$stateFilter = 'Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped'
$callCount = "ec2 describe-instances --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* $stateFilter"
$callImage = "ssm get-parameter --name $($script:HpArmImageParameter)"
# The one read of what the region's new hosts share that a creation makes, after its image's (#0646).
$callShared = 'cloudformation describe-stacks --stack-name agentspace-shared'
$callEvents = "cloudformation describe-stack-events --stack-name $stack --max-items 100 --cli-connect-timeout 5 --cli-read-timeout 10"
$callWhere = "ec2 describe-instances --filters Name=tag:project,Values=$stack $stateFilter"
# The read of a ready host's own instance, by the ID its record holds, right before the deploy of its stack (D252 A6).
$callLook = "ec2 describe-instances --instance-ids $($script:HpHostId)"
function Get-NcCallById([string]$Id) { "cloudformation describe-stacks --stack-name $Id" }
function Get-NcCallResources([string]$Id) { "cloudformation list-stack-resources --stack-name $Id" }
function Get-NcCallDelete([string]$Id) { "cloudformation delete-stack --stack-name $Id" }
function Get-NcCallWait([string]$Id) { "cloudformation wait stack-delete-complete --stack-name $Id" }
# The `--parameter-overrides` of one deploy.
function Get-NcOverrides($Call) {
  $a = @($Call['a'])
  $i = [Array]::IndexOf($a, '--parameter-overrides')
  if ($i -lt 0 -or $i + 1 -ge $a.Count) { return @() }
  @($a[($i + 1)..($a.Count - 1)])
}
# Compare CloudFormation stack work apart from the separate shared-stack read and the deploy parameters.
function Get-NcStackWork($Calls) {
  @($Calls | ForEach-Object { Get-NcText $_ } | Where-Object { $_ -clike 'cloudformation *' -and $_ -cne $callShared } |
    ForEach-Object { if ($_ -clike 'cloudformation deploy *') { 'cloudformation deploy' } else { $_ } })
}
function Get-NcDeploys($Calls) { @($Calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation deploy' }) }
# The zones the deploys named by their subnet, in order; `?` for a deploy that names none of the three.
function Get-NcTried($Calls) {
  @(Get-NcDeploys $Calls | ForEach-Object {
      $over = Get-NcOverrides $_
      $hit = @($zones | Where-Object { $over -ccontains "SubnetId=$($ncSubnets[$_])" })
      if ($hit.Count -eq 1) { $hit[0] } else { '?' }
    })
}

# ---- What a run left ----
# The log's lines as `<step> <outcome>`, joined by commas.
function Get-NcShape($Lines) { (@($Lines | ForEach-Object { "$($_.Step) $($_.Outcome)" + $(if ($_.Step -ceq 'place' -and $_.Rest -cmatch '^ placed=\d+$') { $_.Rest }) })) -join ',' }
function Add-NcShapeProblem($P, $Log, [string]$Want) {
  $got = Get-NcShape $Log.Lines
  if ($got -cne $Want) { $P.Add("The log's lines are not: $Want. Found: $got") }
}
# The rest of the lines of one step and outcome, in order, are exactly those of $Want.
function Add-NcRestProblem($P, $Log, [string]$Step, [string]$Outcome, [string[]]$Want) {
  $got = @($Log.Lines | Where-Object { $_.Step -ceq $Step -and $_.Outcome -ceq $Outcome } | ForEach-Object { $_.Rest })
  if (($got -join "`n") -cne ($Want -join "`n")) { $P.Add("The $Step $Outcome lines do not end as the design says: $($got.Count) lines, not $($Want.Count), or one differs") }
}
function Get-NcNotePath($H, [string]$HostName = 'agentspace') { Join-Path (Get-HpHostFolder $H $HostName) 'run-refused' }
function Add-NcNoteProblem($P, $H, [string]$Sentence, [DateTime]$From, [DateTime]$To, [string]$HostName = 'agentspace') {
  $f = Get-NcNotePath $H $HostName
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { $P.Add("No run-refused note is in the host's folder, not one that says: $Sentence"); return }
  $bytes = [IO.File]::ReadAllBytes($f)
  $text = [Text.Encoding]::UTF8.GetString($bytes)
  $time = if ($text.Length -ge 20) { $text.Substring(0, 20) } else { '' }
  if ($time -cnotmatch $script:HpTimeForm) { $P.Add('The note does not start with a UTC time'); return }
  if (-not (Test-HpSameBytes $bytes ([Text.UTF8Encoding]::new($false).GetBytes("$time $Sentence`n")))) { $P.Add("The note is not, byte for byte, the time, a space, '$Sentence' and one line feed") }
  if (-not (Test-HpTimeBetween $time $From $To)) { $P.Add('The note''s time is not the run''s') }
}
function Add-NcLastLineProblem($P, $Run, [string]$Message) {
  $lines = Get-HpLines $Run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $Message") { $P.Add("The last line of stderr is not: agentspace: $Message") }
}
# No stack ID, which holds `:stack/`, is in the log or in what the run printed.
function Add-NcNoIdProblem($P, $Run, $Log) {
  $logText = if ($null -ne $Log.Bytes) { [Text.Encoding]::UTF8.GetString($Log.Bytes) } else { '' }
  if ($logText.Contains(':stack/')) { $P.Add('The provisioning log holds a stack''s ID') }
  if ($Run.Stderr.Contains(':stack/') -or $Run.Stdout.Contains(':stack/')) { $P.Add('The run printed a stack''s ID') }
}
# The record after a run that made no stack: failed, with no instance and no type.
function Add-NcFailedRecordProblem($P, $H) {
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec) { $P.Add('The record is gone'); return }
  if ($rec['state'] -cne 'failed') { $P.Add("The record's state is '$($rec['state'])', not failed") }
  if ($rec.ContainsKey('instance_id') -or $rec.ContainsKey('instance_type')) { $P.Add('The record holds an instance ID or type, though the run made no host') }
}
# The record of a host that was ready stays ready.
function Add-NcReadyRecordProblem($P, $H) {
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready') { $P.Add('A host that was ready is not left ready') }
}
function Add-NcLeasesKeptProblem($P, $H, $Before) {
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $H)) $Before)) { $P.Add('The lease state file changed: the lease was not left pending, with no reason added') }
}

# ==== A: a creation whose first zone is full and whose second is not ====================================
if (Get-Selected 'A-next-zone') {
  Invoke-HpInHome -Name "A: ${sec}: a creation whose first zone is full" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $id1 = Get-NcStackId 1
    # One instance in us-east-2c: the zones' order is a, b, c.
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpNoStack $stack), (New-NcById $id1), (New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @('us-east-2c')))
      'cloudformation deploy' = @((New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
      'cloudformation describe-stack-events' = @((New-NcEvents -StackId $id1 -Reason (Get-NcSufficient $typeM 'us-east-2a')))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws @()
    $r = Invoke-NcProvision $h $s
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $texts = @($calls | ForEach-Object { Get-NcText $_ })
    $want = @($callStack, $callOfferings, $callCount, $callImage, $callShared, 'cloudformation deploy', $callEvents, (Get-NcCallById $id1), (Get-NcCallResources $id1), (Get-NcCallDelete $id1), (Get-NcCallWait $id1))

    $p = New-HpProblems
    for ($i = 0; $i -lt $want.Count; $i++) {
      $ok = if ($i -ge $texts.Count) { $false } elseif ($want[$i] -ceq 'cloudformation deploy') { $texts[$i].StartsWith('cloudformation deploy ') } else { $texts[$i] -ceq $want[$i] }
      if (-not $ok) { $p.Add("Call $($i + 1) of the first try is not $(($want[$i] -split ' ')[0..1] -join ' ') with the arguments the design gives; the calls: $(Get-NcNames $calls)"); break }
    }
    Add-NcRegionProblem $p $calls
    Write-HpProblems "A: ${sec}: the first try makes the existence check, the offerings, the count, the image read, the deploy and the read of its events, and then reads its stack and resources by the ID the events give, deletes that ID and waits for that ID's delete, naming no stack to delete by name (plants nc4-stack-left, nc6-delete-by-name)" $p

    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $tried = @(Get-NcTried $calls)
    if (($tried -join ',') -cne 'us-east-2a,us-east-2b') { $p.Add("The deploys named the subnets of: $($tried -join ', '), not of us-east-2a and then us-east-2b") }
    # The second try: its own existence check, its deploy and the read-back; the offerings, the count and the image
    # MAY be read again. Nothing is deleted or waited for again.
    $second = @($texts | Select-Object -Skip $want.Count | Where-Object { $_ -cne $callOfferings -and $_ -cne $callCount -and $_ -cne $callImage })
    if ($second.Count -lt 3 -or $second[0] -cne $callStack -or -not $second[1].StartsWith('cloudformation deploy ') -or $second[2] -cne $callStack) { $p.Add("The second try is not its own existence check, its deploy and the read of the new stack; the calls: $(Get-NcNames $calls)") }
    if (@($calls | Where-Object { (Get-HpCallName $_) -cin 'aws cloudformation delete-stack', 'aws cloudformation wait' }).Count -ne 2) { $p.Add('There is not exactly one delete-stack and one wait, the first try''s') }
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $script:HpHostId -or $rec['instance_type'] -cne $typeM) { $p.Add('The host is not recorded ready with its instance and type') }
    $lease = @(Read-HpLeases $h | Where-Object { $_['id'] -ceq $leaseId })
    if ($lease.Count -ne 1 -or $lease[0]['state'] -cne 'ready') { $p.Add('The lease is not ready') }
    Write-HpProblems "A: ${sec}: the run then makes the stack again with the subnet of the next zone, and goes on to record the host ready and place its lease (plants nc1-no-next-zone, nc2-same-zone-again, nc4-stack-left)" $p

    $p = New-HpProblems
    # The set-up of a linux host (#0647): `setup begun`, a part for each of its five steps and `setup done`.
    Add-NcShapeProblem $p $log 'run begun,deploy aws,deploy full,deploy removed,deploy done,start done,setup begun,setup part,setup part,setup part,setup part,setup part,setup done,record done,place done placed=1,run done'
    Add-NcRestProblem $p $log 'deploy' 'full' @(" type=$typeM zone=us-east-2a")
    Add-NcRestProblem $p $log 'deploy' 'removed' @(" stack=$stack")
    Add-NcRestProblem $p $log 'deploy' 'done' @(" type=$typeM")
    Add-NcNoIdProblem $p $r $log
    if (Test-Path -LiteralPath (Get-NcNotePath $h)) { $p.Add('A run-refused note was left by a run that ended well') }
    Write-HpProblems "A: ${sec}: the log holds deploy aws, deploy full type=<type> zone=<zone> and deploy removed stack=<name> before the deploy done line, no line or output holds the stack's ID, and no note is left (plants nc1-no-next-zone, nc12-id-logged)" $p
  }
}

# ==== A, with a usable agentspace-shared: the next zone keeps what the first was given ==================
if (Get-Selected 'A-shared-kept') {
  Invoke-HpInHome -Name "A-shared: ${sec}: a creation whose first zone is full, with a usable agentspace-shared" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $id1 = Get-NcStackId 1
    $profileName = 'agentspace-shared-LinuxInstanceProfile-made0up1'
    $groupId = New-NcId 'sg' '0d0d0d0d0d0d0d0d1'
    $outputs = @(
      @{ OutputKey = 'LinuxInstanceProfile'; OutputValue = $profileName }
      @{ OutputKey = 'WindowsInstanceProfile'; OutputValue = 'agentspace-shared-WindowsInstanceProfile-made0up2' }
      @{ OutputKey = 'SecurityGroup'; OutputValue = $groupId }
      @{ OutputKey = 'VpcId'; OutputValue = $ncVpc }
    )
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpNoStack $stack), (New-NcById $id1), (New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
      'cloudformation describe-stacks agentspace-shared' = @((New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject @{ Stacks = @(@{ StackName = 'agentspace-shared'; StackStatus = 'CREATE_COMPLETE'; Outputs = $outputs }) })))
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @('us-east-2c')))
      'cloudformation deploy' = @((New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
      'cloudformation describe-stack-events' = @((New-NcEvents -StackId $id1 -Reason (Get-NcSufficient $typeM 'us-east-2a')))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws @()
    $r = Invoke-NcProvision $h $s
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    foreach ($m in (Get-HpSharedReadProblems $calls 'Create')) { $p.Add($m) }
    $deploys = @(Get-NcDeploys $calls)
    if ($deploys.Count -ne 2) { $p.Add("There were $($deploys.Count) cloudformation deploy calls, not 2; the calls: $(Get-NcNames $calls)") }
    $given = @(foreach ($d in $deploys) {
        $over = @(Get-NcOverrides $d)
        (@($over | Where-Object { $_.StartsWith('Shared', [StringComparison]::Ordinal) }) -join ' ')
      })
    foreach ($g in $given) { if ($g -cne "SharedInstanceProfile=$profileName SharedSecurityGroup=$groupId") { $p.Add('A deploy was not given the shared profile and security group, in that order') } }
    $tried = @(Get-NcTried $calls)
    if (($tried -join ',') -cne 'us-east-2a,us-east-2b') { $p.Add("The deploys named the subnets of: $($tried -join ', '), not of us-east-2a and then us-east-2b") }
    $text = if ($null -ne $log.Bytes) { [Text.Encoding]::UTF8.GetString($log.Bytes) } else { '' }
    if ($text.Contains($profileName) -or $text.Contains($groupId) -or $r.Stderr.Contains($profileName) -or $r.Stderr.Contains($groupId)) { $p.Add('A line holds the profile''s name or the group''s ID') }
    Write-HpProblems "A-shared: ${sec}: the try in the next zone keeps both shared parameters, and agentspace-shared is read once, before the first deploy (no plant: none of the story's plants edits a retry)" $p
  }
}

# ==== B: a creation with every zone full ================================================================
if (Get-Selected 'B-all-full') {
  Invoke-HpInHome -Name "B: ${sec}: a creation with every zone full" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $ids = @((Get-NcStackId 1), (Get-NcStackId 2), (Get-NcStackId 3))
    # One instance in us-east-2a and two in us-east-2b: the fewest hosts give the order c, a, b.
    $aws = @{
      'cloudformation describe-stacks' = @(
        (New-HpNoStack $stack), (New-NcById $ids[0]), (New-HpNoStack $stack), (New-NcById $ids[1]), (New-HpNoStack $stack), (New-NcById $ids[2]))
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @('us-east-2a', 'us-east-2b', 'us-east-2b')))
      # A fourth deploy, which there MUST NOT be, would succeed, so that a run that makes one exits 0 and fails.
      'cloudformation deploy' = @((New-NcRefusedDeploy), (New-NcRefusedDeploy), (New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
      'cloudformation describe-stack-events' = @(
        (New-NcEvents -StackId $ids[0] -Reason (Get-NcSufficient $typeM 'us-east-2c')), (New-NcEvents -StackId $ids[1] -Reason $capCode), (New-NcEvents -StackId $ids[2] -Reason $capWords))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $order = @('us-east-2c', 'us-east-2a', 'us-east-2b')
    $message = Get-NcMessage $typeM $order

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r $message
    Write-HpProblems "B: ${sec}: every candidate full is exit 1 with the message that names the type and the zones in the order tried, as <a>, <b> and <c> (plants nc1-no-next-zone, nc2-same-zone-again, nc21-zones-misjoined, nc30-one-words-form)" $p

    $p = New-HpProblems
    $tried = @(Get-NcTried $calls)
    if (($tried -join ',') -cne ($order -join ',')) { $p.Add("The deploys named the subnets of: $($tried -join ', '), not of $($order -join ', ')") }
    $removals = @($calls | ForEach-Object { Get-NcText $_ } | Where-Object { $_ -clike 'cloudformation delete-stack *' -or $_ -clike 'cloudformation wait *' })
    $wantRemovals = @(foreach ($id in $ids) { (Get-NcCallDelete $id); (Get-NcCallWait $id) })
    if (($removals -join "`n") -cne ($wantRemovals -join "`n")) { $p.Add("The deletes and waits are not one of each for each try's own stack ID, the last try's included ($($removals.Count) calls, not $($wantRemovals.Count), or one differs); the calls: $(Get-NcNames $calls)") }
    Add-NcRegionProblem $p $calls
    Write-HpProblems "B: ${sec}: each zone is tried once, fewest hosts then name, and each try's own stack is deleted and waited for by its ID, the last full zone's too, with no fourth deploy (plants nc1-no-next-zone, nc2-same-zone-again, nc4-stack-left, nc5-last-stack-left, nc6-delete-by-name, nc30-one-words-form)" $p

    $p = New-HpProblems
    Add-NcShapeProblem $p $log ('run begun,' + ('deploy aws,deploy full,deploy removed,' * 3) + 'deploy failed')
    Add-NcRestProblem $p $log 'deploy' 'full' @($order | ForEach-Object { " type=$typeM zone=$_" })
    Add-NcRestProblem $p $log 'deploy' 'removed' @(" stack=$stack", " stack=$stack", " stack=$stack")
    Add-NcRestProblem $p $log 'deploy' 'failed' @(" type=$typeM reason=$message")
    Add-NcNoIdProblem $p $r $log
    Write-HpProblems "B: ${sec}: the log holds, for each try, deploy aws, deploy full and deploy removed, and then deploy failed type=<type> reason=<the message>, and no line or output holds a stack's ID (plants nc1-no-next-zone, nc2-same-zone-again, nc5-last-stack-left, nc12-id-logged, nc21-zones-misjoined, nc30-one-words-form, nc31-full-refuses-lease)" $p

    $p = New-HpProblems
    Add-NcNoteProblem $p $h (Get-NcSentence $typeM $order) $t0 $t1
    Write-HpProblems "B: ${sec}: the run-refused note says no-capacity, the type and the zones in the order tried, joined by commas (plants nc1-no-next-zone, nc2-same-zone-again, nc20-note-without-zones, nc30-one-words-form)" $p

    $p = New-HpProblems
    Add-NcLeasesKeptProblem $p $h $leasesBefore
    Add-NcFailedRecordProblem $p $h
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held') }
    Write-HpProblems "B: ${sec}: the lease stays pending with no reason added, the record is failed with no instance, and provision.lock is released (plant nc31-full-refuses-lease)" $p
  }
}

# ==== C and D: which zones are candidates ===============================================================
# $C: Key, N, Offered (zone -> types), Tried (the zones, in the order tried), Tag.
function Test-NcCandidates($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $n = $C.Tried.Count
    $ids = @(1..($n + 1) | ForEach-Object { Get-NcStackId $_ })
    $stacks = @(foreach ($i in 0..($n - 1)) { (New-HpNoStack $stack); (New-NcById $ids[$i]) })
    # A deploy past the last candidate, which there MUST NOT be, succeeds.
    $deploys = @(foreach ($i in 1..$n) { New-NcRefusedDeploy }) + @((New-HpStep "deploy-out`n"))
    $events = @(foreach ($i in 0..($n - 1)) { New-NcEvents -StackId $ids[$i] -Reason (Get-NcSufficient $typeM $C.Tried[$i]) })
    $aws = @{
      'cloudformation describe-stacks' = $stacks
      'ec2 describe-instance-type-offerings' = @((New-NcOfferings $C.Offered))
      'ec2 describe-instances' = @((New-NcInstances @()))
      'cloudformation deploy' = $deploys
      'cloudformation describe-stack-events' = $events
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $tried = @(Get-NcTried $calls)
    if (($tried -join ',') -cne ($C.Tried -join ',')) { $p.Add("The deploys named the subnets of: $($tried -join ', '), not of $($C.Tried -join ', ')") }
    if (@($calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation delete-stack' }).Count -ne $n) { $p.Add("There are not $n delete-stack calls, one for each try") }
    Add-NcLastLineProblem $p $r (Get-NcMessage $typeM $C.Tried)
    Add-NcNoteProblem $p $h (Get-NcSentence $typeM $C.Tried) $t0 $t1
    Write-HpProblems "$($C.Key): ${sec}: $($C.N) $($C.Tag)" $p
  }
}
Test-NcCandidates @{
  Key = 'C-first-rule'; N = 'with the one zone that offers the whole ladder full, a zone that offers the size alone is not tried, and the message and the note name that one zone'
  Offered = [ordered]@{ 'us-east-2a' = $ladder; 'us-east-2b' = @($typeM) }; Tried = @('us-east-2a'); Tag = '(plants nc3-next-rule-taken, nc4-stack-left, nc5-last-stack-left, nc20-note-without-zones)'
}
Test-NcCandidates @{
  Key = 'D-size-rule'; N = 'with no zone that offers the whole ladder, each zone that offers the size is tried, and the message names them as <a> and <b>'
  Offered = [ordered]@{ 'us-east-2a' = @($typeM); 'us-east-2b' = @($typeM) }; Tried = @('us-east-2a', 'us-east-2b'); Tag = '(plants nc1-no-next-zone, nc2-same-zone-again, nc4-stack-left, nc5-last-stack-left, nc20-note-without-zones, nc21-zones-misjoined)'
}

# ==== E: no network listed ==============================================================================
if (Get-Selected 'E-no-network') {
  Invoke-HpInHome -Name "E: ${sec}: a creation with no network listed, which AWS has no capacity for" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease)) -NoNetwork
    $id1 = Get-NcStackId 1
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpNoStack $stack), (New-NcById $id1), (New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
      'cloudformation deploy' = @((New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
      'cloudformation describe-stack-events' = @((New-NcEvents -StackId $id1 -Reason $capCode))
      'ec2 describe-instances' = @((New-NcInstances @('us-east-2a')))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws @()
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $message = Get-NcMessage $typeM @()

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r $message
    $texts = @($calls | ForEach-Object { if ((Get-HpCallName $_) -ceq 'aws cloudformation deploy') { 'cloudformation deploy' } else { Get-NcText $_ } })
    $want = @($callStack, $callImage, $callShared, 'cloudformation deploy', $callEvents, (Get-NcCallById $id1), (Get-NcCallResources $id1), (Get-NcCallDelete $id1), (Get-NcCallWait $id1))
    if (($texts -join "`n") -cne ($want -join "`n")) { $p.Add("The calls are not one try's, its stack removed by its ID and nothing after; the calls: $(Get-NcNames $calls)") }
    Write-HpProblems "E: ${sec}: with no network there is one place to try and no offerings or count: exit 1 with the message that says the host's zone, the stack deleted and waited for by its ID and no second deploy (plants nc4-stack-left, nc5-last-stack-left, nc6-delete-by-name, nc32-no-network-tried-again)" $p

    $p = New-HpProblems
    Add-NcShapeProblem $p $log 'run begun,deploy aws,deploy full,deploy removed,deploy failed'
    Add-NcRestProblem $p $log 'deploy' 'full' @(" type=$typeM")
    Add-NcRestProblem $p $log 'deploy' 'removed' @(" stack=$stack")
    Add-NcRestProblem $p $log 'deploy' 'failed' @(" type=$typeM reason=$message")
    Add-NcNoteProblem $p $h (Get-NcSentence $typeM @()) $t0 $t1
    Add-NcFailedRecordProblem $p $h
    Write-HpProblems "E: ${sec}: with no network the log's full line has no zone field, the note says no-capacity and the type alone, and the record is failed (plants nc5-last-stack-left, nc12-id-logged, nc31-full-refuses-lease, nc32-no-network-tried-again)" $p
  }
}

# ==== F: a stack that is left ===========================================================================
# $C: Key, N, Events (a scriptblock giving the events step for the try's stack ID), ById, Resources, Delete, Wait,
# Again (the second existence check's step, or none for no stack), After (calls after the events read, as
# `describe`, `resources`, `delete`, `wait`, `check`), Shape (the log's lines), Reason (the
# `deploy kept` line's reason, or none where there is no such line), Unremoved (the `deploy unremoved` line's, the
# same way), Message and Sentence (the run's and the note's, where they are not a failed deploy's), CallTag (the calls'
# result's, where it is not Tag) and Tag. Every case has a network of three zones, so that a further try is seen as a
# second deploy.
function Test-NcLeft($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $id1 = Get-NcStackId 1
    $byId = if ($C.ContainsKey('ById')) { $C.ById } else { New-NcById $id1 }
    $resources = if ($C.ContainsKey('Resources')) { $C.Resources } else { $ncEmptyResources }
    $delete = if ($C.ContainsKey('Delete')) { $C.Delete } else { New-HpStep '' }
    $wait = if ($C.ContainsKey('Wait')) { $C.Wait } else { New-HpStep '' }
    $again = if ($C.ContainsKey('Again')) { $C.Again } else { New-HpNoStack $stack }
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpNoStack $stack), $byId, $again)
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @()))
      # A second deploy, which there MUST NOT be, succeeds.
      'cloudformation deploy' = @((New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
      'cloudformation describe-stack-events' = @((& $C.Events $id1))
      'cloudformation list-stack-resources' = @($resources)
      'cloudformation delete-stack' = @($delete)
      'cloudformation wait' = @($wait)
    }
    Set-NcScenario $h $s $aws
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $message = if ($C.ContainsKey('Message')) { $C.Message } else { $deployFailed }
    $sentence = if ($C.ContainsKey('Sentence')) { $C.Sentence } else { $deploySentence }
    $messageSay = if ($C.ContainsKey('Message')) { 'the message of a refused stack' } else { 'the deploy''s own message' }

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r $message
    $head = @($callStack, $callOfferings, $callCount, $callImage, $callShared, 'cloudformation deploy', $callEvents)
    $texts = @($calls | ForEach-Object { if ((Get-HpCallName $_) -ceq 'aws cloudformation deploy') { 'cloudformation deploy' } else { Get-NcText $_ } })
    $tail = @($C.After | ForEach-Object { switch ($_) { 'describe' { Get-NcCallById $id1 } 'resources' { Get-NcCallResources $id1 } 'delete' { Get-NcCallDelete $id1 } 'wait' { Get-NcCallWait $id1 } 'check' { $callStack } } })
    $got = @($texts | Select-Object -Skip $head.Count)
    if ((@($texts | Select-Object -First $head.Count) -join "`n") -cne ($head -join "`n")) { $p.Add("The try's calls up to the read of its events are not as expected; the calls: $(Get-NcNames $calls)") }
    elseif (($got -join "`n") -cne ($tail -join "`n")) { $p.Add("After the events read the calls are not: $(if ($C.After.Count) { $C.After -join ', ' } else { 'none' }); the calls: $(Get-NcNames $calls)") }
    $callTag = if ($C.ContainsKey('CallTag')) { $C.CallTag } else { $C.Tag }
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): exit 1 with $messageSay, $(if (@($C.After) -ccontains 'delete') { 'the one delete-stack of its ID' } else { 'no delete-stack call' }) and no further zone tried $callTag" $p

    $p = New-HpProblems
    Add-NcShapeProblem $p $log $C.Shape
    Add-NcRestProblem $p $log 'deploy' 'kept' @(if ($C.Reason) { " stack=$stack reason=$($C.Reason)" })
    Add-NcRestProblem $p $log 'deploy' 'unremoved' @(if ($C.Unremoved) { " stack=$stack reason=$($C.Unremoved)" })
    Add-NcRestProblem $p $log 'deploy' 'refused' @(if ($C.Shape.Contains('deploy refused')) { " stack=$stack" })
    Add-NcRestProblem $p $log 'deploy' 'failed' @(" type=$typeM reason=$message")
    Add-NcNoIdProblem $p $r $log
    Add-NcNoteProblem $p $h $sentence $t0 $t1
    Add-NcLeasesKeptProblem $p $h $leasesBefore
    Add-NcFailedRecordProblem $p $h
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): the log ends $(if ($C.Reason) { 'with deploy kept stack=<name> reason=<why> and then ' } elseif ($C.Unremoved) { 'with deploy unremoved stack=<name> reason=<why>, no kept line, and then ' })$(if ($C.Shape.Contains('deploy refused')) { 'deploy refused stack=<name> and then ' })deploy failed with $messageSay, the note reads '$sentence', and the lease stays pending $($C.Tag)" $p
  }
}
$shapeKept = 'run begun,deploy aws,deploy full,deploy kept,deploy failed'
$shapeUnremoved = 'run begun,deploy aws,deploy full,deploy unremoved,deploy failed'
$shapeToday = 'run begun,deploy aws,deploy failed'
$shapeUnremovedRefused = 'run begun,deploy aws,deploy full,deploy unremoved,deploy refused,deploy failed'
$refusedMessage = "AWS refused stack '$stack'. Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'."
$capEvents = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeM 'us-east-2a') }
$callId = Get-NcStackId 1
Test-NcLeft @{
  Key = 'F-beginning'; N = 'the event that began the operation is an UPDATE_IN_PROGRESS, not the stack''s own CREATE_IN_PROGRESS'
  Events = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeM 'us-east-2a') -Begin 'UPDATE_IN_PROGRESS' }; After = @(); Shape = $shapeKept
  Reason = 'The operation that failed is not a creation.'; Tag = '(plant nc8-any-beginning)'
}
Test-NcLeft @{
  Key = 'F-old'; N = 'the event that began the operation is older than the deploy, so no reason is read'
  Events = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeM 'us-east-2a') -Old }; After = @(); Shape = 'run begun,deploy failed'
  CallTag = '(no plant: the age of the creation alone keeps this stack)'; Tag = '(plant nc38-old-beginning-taken)'
}
Test-NcLeft @{
  Key = 'F-just-before'; N = 'the creation''s event is stamped just before this try''s deploy, within the 60 seconds a reason is told for'
  Events = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeM 'us-east-2a') -JustBefore }; After = @(); Shape = $shapeKept
  Reason = 'The creation began before this try''s deploy.'; Tag = '(plant nc40-began-before-unchecked)'
}
Test-NcLeft @{
  Key = 'F-other-reason'; N = 'the failure is not one of capacity'
  Events = { param($id) New-NcEvents -StackId $id -Reason 'Made up: the requested configuration is not supported.' }; After = @(); Shape = $shapeToday; Tag = '(plant nc9-any-failure-removed)'
}
Test-NcLeft @{
  Key = 'F-vcpu'; N = 'the failure is the account''s vCPU limit, which is not one of capacity'
  Events = { param($id) New-NcEvents -StackId $id -Reason "$vcpuText $requestId" }; After = @(); Shape = $shapeToday; Tag = '(plants nc9-any-failure-removed, nc13-vcpu-is-capacity)'
}
Test-NcLeft @{
  Key = 'F-status'; N = 'the read of the stack by its ID answers ROLLBACK_FAILED'
  Events = $capEvents; ById = (New-NcById (Get-NcStackId 1) 'ROLLBACK_FAILED'); After = @('describe'); Shape = $shapeKept
  Reason = 'The stack is not ROLLBACK_COMPLETE.'; Tag = '(plant nc10-status-unread)'
}
Test-NcLeft @{
  Key = 'F-other-id'; N = 'the read of the stack by its ID answers another stack''s ID'
  Events = $capEvents; ById = (New-NcById (Get-NcStackId 9)); After = @('describe'); Shape = $shapeKept
  Reason = 'The stack''s ID did not answer with that same stack.'; Tag = '(plant nc33-answered-id-unread)'
}
Test-NcLeft @{
  Key = 'F-read-fails'; N = 'the read of the stack by its ID fails'
  Events = $capEvents; ById = (New-HpStep '' (Get-NcDeniedText 'DescribeStacks' $callId) 254); After = @('describe'); Shape = $shapeKept
  Reason = (Get-NcDeniedText 'DescribeStacks' $stack); Tag = '(plant nc34-failed-read-removes)'
}
Test-NcLeft @{
  Key = 'F-other-name'; N = 'the events'' stack ID is of a stack of another name'
  Events = { param($id) New-NcEvents -StackId (Get-NcStackId 1 'agentspace-host-other') -Reason (Get-NcSufficient $typeM 'us-east-2a') }
  ById = (New-NcById (Get-NcStackId 1 'agentspace-host-other') 'ROLLBACK_COMPLETE' 'agentspace-host-other'); After = @(); Shape = $shapeKept
  Reason = 'The creation''s event holds no ID of this stack.'; Tag = '(plant nc35-arn-name-unchecked)'
}
Test-NcLeft @{
  Key = 'F-live-resources'; N = 'the rollback of this try left a live resource'
  Events = $capEvents; Resources = (New-NcResources @('DELETE_FAILED')); After = @('describe', 'resources'); Shape = $shapeKept
  Reason = 'The stack still has resources.'; Sentence = "This host's setup failed: stack-stuck."; Tag = '(plant cf3-live-resources)'
}
Test-NcLeft @{
  Key = 'F-delete-fails'; N = 'AWS refuses the delete of the stack'
  Events = $capEvents; Delete = (New-HpStep '' (Get-NcDeniedText 'DeleteStack' $callId) 254); After = @('describe', 'resources', 'delete'); Shape = $shapeUnremovedRefused
  Unremoved = (Get-NcDeniedText 'DeleteStack' $stack); Message = $refusedMessage; Sentence = "This host's setup failed: stack-refused."
  CallTag = '(plants nc4-stack-left, nc6-delete-by-name, nc11-failed-removal-goes-on)'
  Tag = '(plants nc4-stack-left, nc11-failed-removal-goes-on, nc41-unremoved-said-kept, sr9-any-failure-refused, sr16-refused-removal-is-deploy, sr18-no-refused-line)'
}
Test-NcLeft @{
  Key = 'F-wait-fails'; N = 'the wait for the delete fails'
  Events = $capEvents; Wait = (New-HpStep '' (Get-NcWaitText $callId) 255); After = @('describe', 'resources', 'delete', 'wait'); Shape = $shapeUnremoved
  Unremoved = (Get-NcWaitText $stack); CallTag = '(plants nc4-stack-left, nc6-delete-by-name, nc11-failed-removal-goes-on)'; Tag = '(plants nc4-stack-left, nc11-failed-removal-goes-on, nc41-unremoved-said-kept)'
}
Test-NcLeft @{
  Key = 'F-made-between'; N = 'a stack of the name is there again when the run looks, after it removed its own'
  Events = $capEvents; Again = (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM); After = @('describe', 'resources', 'delete', 'wait', 'check')
  Shape = 'run begun,deploy aws,deploy full,deploy removed,deploy kept,deploy failed'; Reason = 'A stack of that name was made since the last try.'; CallTag = '(plants nc1-no-next-zone, nc4-stack-left, nc6-delete-by-name, nc39-made-between-unread)'; Tag = '(plants nc1-no-next-zone, nc12-id-logged, nc39-made-between-unread)'
}

# ==== G: a resize =======================================================================================
# $C: Key, N, Lease, Type (passed by the deploy, or '' for none), Events (a scriptblock), Where (the answer of the
# instance reads, or none for no read after the events), Full (the log's full line's rest, or $null for no full line), Sentence, CallTag
# (the calls' result's) and Tag (the note's result's).
function Test-NcResize($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    Initialize-Nc $h -State 'ready' -Leases @((& $C.Lease)) -NoNetwork
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_COMPLETE' $script:HpHostId $typeM))
      'cloudformation deploy' = @((New-NcRefusedDeploy))
      'cloudformation describe-stack-events' = @((& $C.Events (Get-NcStackId 1)))
    }
    if ($C.ContainsKey('Where')) { $aws['ec2 describe-instances'] = @($C.Where) }
    Set-NcScenario $h $s $aws
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r $deployFailed
    $texts = @($calls | ForEach-Object { if ((Get-HpCallName $_) -ceq 'aws cloudformation deploy') { 'cloudformation deploy' } else { Get-NcText $_ } })
    $want = @($callStack, $callLook, 'cloudformation deploy', $callEvents) + @(if ($C.ContainsKey('Where')) { $callWhere })
    if (($texts -join "`n") -cne ($want -join "`n")) { $p.Add("The calls are not the existence check, the read of the instance by its ID, the deploy, the events read$(if ($C.ContainsKey('Where')) { ' and one read of the host''s instance by its stack''s tag' }), with no delete and no other; the calls: $(Get-NcNames $calls)") }
    Add-NcRegionProblem $p $calls
    $dc = @(Get-NcDeploys $calls)
    if ($dc.Count -eq 1) {
      $over = @(Get-NcOverrides $dc[0])
      $wantOver = @(if ($C.Type) { "InstanceType=$($C.Type)" })
      if (($over -join "`n") -cne ($wantOver -join "`n")) { $p.Add("The update does not pass $(if ($C.Type) { "InstanceType=$($C.Type) alone" } else { 'no parameter' })") }
    }
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): exit 1 with the deploy's own message, $(if ($C.ContainsKey('Where')) { 'one read of the instance after the events' } else { 'no read of the instance' }) and no delete-stack $($C.CallTag)" $p

    $p = New-HpProblems
    Add-NcNoteProblem $p $h $C.Sentence $t0 $t1
    Add-NcRestProblem $p $log 'deploy' 'full' @(if ($C.Full) { $C.Full })
    if (@($log.Lines | Where-Object { $_.Outcome -cin 'removed', 'kept' }).Count -gt 0) { $p.Add('The log of an update holds a removed or a kept line, which are a creation''s') }
    Add-NcRestProblem $p $log 'deploy' 'failed' @($(if ($C.Type) { " type=$($C.Type)" }) + " reason=$deployFailed")
    Add-NcReadyRecordProblem $p $h
    Add-NcLeasesKeptProblem $p $h $leasesBefore
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): the note reads '$($C.Sentence)', $(if ($C.Full) { 'the log says which type, and zone, were full, ' } else { 'the log holds no full line, ' })the host stays ready and the lease pending $($C.Tag)" $p
  }
}
$capUpdate = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeL 'us-east-2b') -Begin 'UPDATE_IN_PROGRESS' }
Test-NcResize @{
  Key = 'G-resize'; N = 'a resize that AWS has no capacity for'; Lease = { New-NcLease 'l' }; Type = $typeL; Events = $capUpdate
  Where = (New-NcInstances @('us-east-2b') 'running' $typeM); Full = " type=$typeL zone=us-east-2b"
  Sentence = (Get-NcSentence $typeL @('us-east-2b')); CallTag = '(plant nc14-resize-stays-deploy)'; Tag = '(plants nc14-resize-stays-deploy, nc20-note-without-zones, nc37-type-of-instance-first)'
}
Test-NcResize @{
  Key = 'G-resize-no-type'; N = 'an update that passed no type, a ready lease holding the host, takes the type from the instance it read'; Lease = { New-NcHeldLease }; Type = ''; Events = $capUpdate
  Where = (New-NcInstances @('us-east-2b') 'running' 'm9g.4xlarge'); Full = ' type=m9g.4xlarge zone=us-east-2b'
  Sentence = (Get-NcSentence 'm9g.4xlarge' @('us-east-2b')); CallTag = '(plants nc14-resize-stays-deploy, nc22-type-of-deploy-only)'; Tag = '(plants nc14-resize-stays-deploy, nc20-note-without-zones, nc22-type-of-deploy-only)'
}
Test-NcResize @{
  Key = 'G-resize-read-fails'; N = 'a resize whose read of the instance fails leaves the zone out and keeps the cause and the message'; Lease = { New-NcLease 'l' }; Type = $typeL; Events = $capUpdate
  Where = (New-NcDenied 'DescribeInstances'); Full = " type=$typeL"
  Sentence = (Get-NcSentence $typeL @()); CallTag = '(plant nc14-resize-stays-deploy)'; Tag = '(plants nc14-resize-stays-deploy, nc19-failed-read-loses-cause)'
}
Test-NcResize @{
  Key = 'G-resize-vcpu'; N = 'a resize past the vCPU limit keeps the cause deploy'; Lease = { New-NcLease 'l' }; Type = $typeL
  Events = { param($id) New-NcEvents -StackId $id -Reason "$vcpuText $requestId" -Begin 'UPDATE_IN_PROGRESS' }; Full = $null
  Sentence = $deploySentence; CallTag = '(plant nc13-vcpu-is-capacity)'; Tag = '(plant nc13-vcpu-is-capacity)'
}
Test-NcResize @{
  Key = 'G-rollback-failed'; N = 'a resize with no capacity whose stack is left UPDATE_ROLLBACK_FAILED for a reason that is not capacity keeps the cause deploy'; Lease = { New-NcLease 'l' }; Type = $typeL
  Events = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeL 'us-east-2b') -Begin 'UPDATE_IN_PROGRESS' -RollbackFailed }; Full = $null
  Sentence = $deploySentence; CallTag = '(plant nc15-rollback-failed-unread)'; Tag = '(plant nc15-rollback-failed-unread)'
}
# A rollback that failed is judged by why it did, since the next run goes on with it; the type is then the instance's
# own, which the rollback was putting back.
Test-NcResize @{
  Key = 'G-rollback-full'; N = 'a resize whose rollback then failed for want of a free host ends no-capacity, with the type of the instance'; Lease = { New-NcLease 'l' }; Type = $typeL
  Events = { param($id) New-NcEvents -StackId $id -Reason (Get-NcSufficient $typeL 'us-east-2b') -Begin 'UPDATE_IN_PROGRESS' -RollbackFailed -RollbackReason (Get-NcSufficient $typeM 'us-east-2b') }
  Where = (New-NcInstances @('us-east-2b') 'running' $typeM); Full = " type=$typeM zone=us-east-2b"
  Sentence = (Get-NcSentence $typeM @('us-east-2b')); CallTag = '(plants nc14-resize-stays-deploy, nc22-type-of-deploy-only)'; Tag = '(plants nc14-resize-stays-deploy, nc15-rollback-failed-unread, nc20-note-without-zones, nc22-type-of-deploy-only)'
}

# ==== H: a start, on a full run =========================================================================
# $C: Key, N, Start (the refusal of start-instances), Where (the third answer of describe-instances, or none when
# the start step's read is the last), Full (the rest of the start full line, or $null for none), Sentence, CallTag (the calls'
# result's) and Tag (the note's result's).
function Test-NcStart($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    Initialize-Nc $h -State 'ready' -Leases @((New-NcLease)) -NoNetwork
    # The host is stopped at the read before the deploy (D252 A6), and at the start step's read after it.
    $describe = @((New-NcInstances @('us-east-2c') 'stopped' $typeL), (New-NcInstances @('us-east-2c') 'stopped' $typeL))
    if ($C.ContainsKey('Where')) { $describe += $C.Where }
    $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists
    $aws['ec2 describe-instances'] = $describe
    $aws['ec2 start-instances'] = @((New-HpStep '' $C.Start 254))
    Set-NcScenario $h $s $aws
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r $C.Start
    $at = -1
    for ($i = 0; $i -lt $calls.Count; $i++) { if ((Get-HpCallName $calls[$i]) -ceq 'aws ec2 start-instances') { $at = $i; break } }
    $after = @(if ($at -ge 0) { $calls | Select-Object -Skip ($at + 1) })
    $want = @(if ($C.Full) { $callWhere })
    if ($at -lt 0) { $p.Add('No start-instances call was made') }
    elseif ((@($after | ForEach-Object { Get-NcText $_ }) -join "`n") -cne ($want -join "`n")) { $p.Add("After the refused start the calls are not $(if ($C.Full) { 'the one read of the instance by its stack''s tag' } else { 'none' }); the calls: $(Get-NcNames $calls)") }
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): exit 1 with AWS's own text as the message, and $(if ($C.Full) { 'one read of the instance' } else { 'no further call' }) after the refused start $($C.CallTag)" $p

    $p = New-HpProblems
    Add-NcShapeProblem $p $log $(if ($C.Full) { 'run begun,deploy done,start full,start failed' } else { 'run begun,deploy done,start failed' })
    if ($C.Full) { Add-NcRestProblem $p $log 'start' 'full' @($C.Full) }
    Add-NcRestProblem $p $log 'start' 'failed' @(" reason=$($C.Start)")
    Add-NcNoteProblem $p $h $C.Sentence $t0 $t1
    Add-NcReadyRecordProblem $p $h
    Add-NcLeasesKeptProblem $p $h $leasesBefore
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): the note reads '$($C.Sentence)', $(if ($C.Full) { 'the log holds start full before start failed, ' })the host stays ready and the lease pending $($C.Tag)" $p
  }
}
Test-NcStart @{
  Key = 'H-start'; N = 'a start that AWS has no capacity for'; Start = $capStart
  Where = (New-NcInstances @('us-east-2c') 'stopped' $typeL); Full = " type=$typeL zone=us-east-2c"
  Sentence = (Get-NcSentence $typeL @('us-east-2c')); CallTag = '(plant nc16-start-stays-start)'; Tag = '(plants nc16-start-stays-start, nc20-note-without-zones)'
}
Test-NcStart @{
  Key = 'H-start-read-fails'; N = 'a start whose zone read fails keeps the last observed type in the record and leaves the zone out'; Start = $capStart
  Where = (New-NcDenied 'DescribeInstances'); Full = " type=$typeL"
  Sentence = (Get-NcSentence $typeL @()); CallTag = '(plant nc16-start-stays-start)'; Tag = '(plants nc16-start-stays-start, nc19-failed-read-loses-cause, nc36-no-record-fallback)'
}
Test-NcStart @{
  Key = 'H-start-vcpu'; N = 'a start past the vCPU limit keeps the cause start'; Start = $vcpuStart; Full = $null
  Sentence = $startSentence; CallTag = '(plant nc13-vcpu-is-capacity)'; Tag = '(plant nc13-vcpu-is-capacity)'
}

# ==== I: a quick start ==================================================================================
# A first run, a full one, records full_run_at and the fingerprint, so that the next run makes a quick start.
function Initialize-NcQuick($P, $H, $S) {
  Initialize-Nc $H -State 'ready' -Leases @((New-NcLease)) -NoNetwork
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
  Set-NcScenario $H $S (Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists) @()
  $r = Invoke-NcProvision $H $S
  $text = if (Test-Path -LiteralPath (Get-HpHostsFile $H)) { [IO.File]::ReadAllText((Get-HpHostsFile $H)) } else { '' }
  if ($r.TimedOut -or $r.ExitCode -ne 0 -or $text -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $P.Add('The first run, a full run, did not leave what a quick start needs') }
}
function Set-NcQuickScenario($H, $S, [string]$Refusal) {
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists
  $aws['ec2 describe-instances'] = @((New-NcInstances @('us-east-2c') 'stopped' $typeM))
  $aws['ec2 start-instances'] = @((New-HpStep '' $Refusal 254))
  Set-NcScenario $H $S $aws @()
}
if (Get-Selected 'I-quick') {
  Invoke-HpInHome -Name "I: ${sec}: a quick start that AWS has no capacity for" -Body {
    param($h, $s)
    $p = New-HpProblems
    Initialize-NcQuick $p $h $s
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    Set-NcQuickScenario $h $s $capStart
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $new = @((Read-HpLog $h 'agentspace').Lines | Select-Object -Skip $before)
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r $capStart
    if (@($calls | Where-Object { (Get-HpCallName $_) -clike 'aws cloudformation *' }).Count -gt 0) { $p.Add("A CloudFormation call was made, so the run went on to the full run; the calls: $(Get-NcNames $calls)") }
    if (@($calls | Where-Object { (Get-HpCallName $_) -ceq 'aws ec2 start-instances' }).Count -ne 1) { $p.Add('There is not exactly one start-instances call') }
    Write-HpProblems "I: ${sec}: a quick start that AWS has no capacity for ends the run, exit 1 with AWS's own text, with no full run and so no second start (plants nc16-start-stays-start, nc17-quick-goes-on)" $p

    $p = New-HpProblems
    $shape = Get-NcShape $new
    if ($shape -cne 'run begun,quick begun,start full,quick failed') { $p.Add("The run's lines are not run begun, quick begun, start full and quick failed. Found: $shape") }
    else {
      if ($new[2].Rest -cne " type=$typeM zone=us-east-2c") { $p.Add('The start full line does not say the type and zone') }
      if ($new[3].Rest -cne " reason=$capStart") { $p.Add('The failed line''s reason is not AWS''s own text') }
    }
    Add-NcNoteProblem $p $h (Get-NcSentence $typeM @('us-east-2c')) $t0 $t1
    Add-NcReadyRecordProblem $p $h
    Write-HpProblems "I: ${sec}: the quick start's log ends with start full and then quick failed, the note says no-capacity, the type and zone, and the host stays ready (plants nc16-start-stays-start, nc17-quick-goes-on, nc20-note-without-zones)" $p
  }
}
if (Get-Selected 'I-quick-vcpu') {
  Invoke-HpInHome -Name "I: ${sec}: a quick start past the vCPU limit" -Body {
    param($h, $s)
    $p = New-HpProblems
    Initialize-NcQuick $p $h $s
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    Set-NcQuickScenario $h $s $vcpuStart
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $new = @((Read-HpLog $h 'agentspace').Lines | Select-Object -Skip $before)
    Add-HpRunProblems $p $r 1
    $shape = Get-NcShape $new
    if ($shape -cne 'run begun,quick begun,quick failed,deploy done,start failed') { $p.Add("The run did not go on in full: its lines are not run begun, quick begun, quick failed, deploy done, start failed. Found: $shape") }
    Add-NcNoteProblem $p $h $startSentence $t0 $t1
    Write-HpProblems "I: ${sec}: a quick start past the vCPU limit goes on as a full run, as every other quick failure does (plants nc13-vcpu-is-capacity, nc18-any-quick-failure-ends)" $p
  }
}

# ==== J: a creation at a GPU type, every zone full ======================================================
if (Get-Selected 'J-gpu') {
  Invoke-HpInHome -Name "J: ${sec}: a creation at a GPU type with every zone full" -Body {
    param($h, $s)
    $lease = New-GpLease -N '1' -Size 'xl' -Gpu 'l4'
    $name = $script:GpStack
    $ids = @((Get-NcStackId 1 $name), (Get-NcStackId 2 $name), (Get-NcStackId 3 $name))
    $aws = Get-GpCreating
    $aws['cloudformation describe-stacks'] = @(
      (New-HpNoStack $name), (New-NcById $ids[0] 'ROLLBACK_COMPLETE' $name), (New-HpNoStack $name), (New-NcById $ids[1] 'ROLLBACK_COMPLETE' $name),
      (New-HpNoStack $name), (New-NcById $ids[2] 'ROLLBACK_COMPLETE' $name))
    $aws['cloudformation deploy'] = @((New-NcRefusedDeploy), (New-NcRefusedDeploy), (New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
    $aws['cloudformation describe-stack-events'] = @(0..2 | ForEach-Object { New-NcEvents -StackId $ids[$_] -Name $name -Reason (Get-NcSufficient 'g6.4xlarge' $zones[$_]) })
    $aws['cloudformation list-stack-resources'] = @($ncEmptyResources)
    $aws['cloudformation delete-stack'] = @((New-HpStep ''))
    $aws['cloudformation wait'] = @((New-HpStep ''))
    Initialize-Gp -H $h -S $s -Record (New-GpRecord -State 'creating') -Leases @($lease) -Aws $aws
    Set-GpRegions $h
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs -Timeout 180
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h $script:GpHostName

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r (Get-NcMessage 'g6.4xlarge' $zones)
    $removals = @($calls | ForEach-Object { Get-NcText $_ } | Where-Object { $_ -clike 'cloudformation delete-stack *' })
    if (($removals -join "`n") -cne (@($ids | ForEach-Object { Get-NcCallDelete $_ }) -join "`n")) { $p.Add('There is not one delete-stack for each try''s own stack ID') }
    Add-NcRestProblem $p $log 'deploy' 'full' @($zones | ForEach-Object { " type=g6.4xlarge zone=$_" })
    Add-NcRestProblem $p $log 'deploy' 'removed' @(1..3 | ForEach-Object { " stack=$name" })
    Add-NcNoteProblem $p $h (Get-NcSentence 'g6.4xlarge' $zones) $t0 $t1 $script:GpHostName
    Add-NcLeasesKeptProblem $p $h $leasesBefore
    Write-HpProblems "J: ${sec}: a creation at a GPU type whose zones are all full tries each, removes each stack, and leaves the lease pending with the note that names the GPU type, which holds a full stop (plants nc1-no-next-zone, nc2-same-zone-again, nc4-stack-left, nc5-last-stack-left, nc6-delete-by-name, nc12-id-logged, nc20-note-without-zones, nc21-zones-misjoined)" $p
  }
}

# ==== K: a throttled creation, then a full zone with AWS advice =========================================
$ncThrottle = 'An error occurred (Throttling) when calling the DescribeChangeSet operation (reached max retries: 15): Rate exceeded'
if (Get-Selected 'K-throttle-then-capacity') {
  Invoke-HpInHome -Name "K: ${sec}: a throttled creation followed by a full zone" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $reviewId = Get-NcStackId 1
    $advice = "You can currently get $typeM capacity by not specifying an Availability Zone in your request or choosing us-east-2c."
    $aws = @{
      'cloudformation describe-stacks' = @(
        (New-HpNoStack $stack), (New-NcById $reviewId 'REVIEW_IN_PROGRESS'),
        (New-NcById $reviewId 'REVIEW_IN_PROGRESS'), (New-NcById $reviewId), (New-HpNoStack $stack),
        (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @('us-east-2c')))
      'cloudformation deploy' = @((New-HpStep '' "$ncThrottle`n" 254), (New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
      'cloudformation describe-stack-events' = @(
        (New-HpStep '{"StackEvents":[]}'),
        (New-NcEvents -StackId $reviewId -Reason "$(Get-NcSufficient $typeM 'us-east-2a') $advice"))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws
    $r = Invoke-NcProvision $h $s
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'

    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $tried = @(Get-NcTried $calls)
    if (($tried -join ',') -cne 'us-east-2a,us-east-2a,us-east-2c') { $p.Add('The run did not retry the throttled zone, then go to the zone AWS suggested') }
    $stackWork = @(Get-NcStackWork $calls)
    $want = @(
      $callStack, 'cloudformation deploy', $callEvents,
      $callStack, (Get-NcCallResources $reviewId), (Get-NcCallById $reviewId), 'cloudformation deploy', $callEvents,
      (Get-NcCallById $reviewId), (Get-NcCallResources $reviewId), (Get-NcCallDelete $reviewId), (Get-NcCallWait $reviewId),
      $callStack, 'cloudformation deploy', $callStack)
    if (($stackWork -join "`n") -cne ($want -join "`n")) { $p.Add("The run did not verify the review stack before retry or remove it by ID only after rollback; the calls: $(Get-NcNames $calls)") }
    Add-NcRegionProblem $p $calls
    Add-NcReadyRecordProblem $p $h
    $lease = @(Read-HpLeases $h | Where-Object { $_['id'] -ceq $leaseId })
    if ($lease.Count -ne 1 -or $lease[0]['state'] -cne 'ready') { $p.Add('The lease is not ready in the same run') }
    if (Test-Path -LiteralPath (Get-NcNotePath $h)) { $p.Add('A run-refused note was left by a run that ended well') }
    Add-NcNoIdProblem $p $r $log
    Write-HpProblems "K: ${sec}: one run retries after throttling, reuses its empty review stack, removes it by ID after rollback and places the lease in AWS's suggested zone (plants cf1-no-throttle-retry, cf2-ignore-zone-advice)" $p

    $p = New-HpProblems
    $shape = Get-NcShape $log.Lines
    if ($shape -cnotmatch '\bdeploy throttled\b.*\bdeploy full\b.*\bdeploy done\b') { $p.Add('The provisioning log does not record throttling before the full zone and eventual deployment') }
    Add-NcRestProblem $p $log 'deploy' 'throttled' @(' reason=AWS answered too many calls.')
    Write-HpProblems "K: ${sec}: the log reports that AWS answered too many calls before the full zone and eventual deployment (plant cf1-no-throttle-retry)" $p
  }
}

if (Get-Selected 'K-throttle-exhausted') {
  Invoke-HpInHome -Name "K: ${sec}: AWS throttles the retry too" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $reviewId = Get-NcStackId 1
    $aws = @{
      'cloudformation describe-stacks' = @(
        (New-HpNoStack $stack), (New-NcById $reviewId 'REVIEW_IN_PROGRESS'), (New-NcById $reviewId 'REVIEW_IN_PROGRESS'))
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @()))
      'cloudformation deploy' = @((New-HpStep '' "$ncThrottle`n" 254))
      'cloudformation describe-stack-events' = @((New-HpStep '{"StackEvents":[]}'))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
    }
    Set-NcScenario $h $s $aws
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NcLastLineProblem $p $r 'AWS answered too many calls while deploying the stack.'
    $want = @(
      $callStack, 'cloudformation deploy', $callEvents, $callStack,
      (Get-NcCallResources $reviewId), (Get-NcCallById $reviewId), 'cloudformation deploy', $callEvents)
    if ((@(Get-NcStackWork $calls) -join "`n") -cne ($want -join "`n")) { $p.Add("The run did not end after one retry and leave the review stack alone; the calls: $(Get-NcNames $calls)") }
    Add-NcRestProblem $p $log 'deploy' 'throttled' @(' reason=AWS answered too many calls.', ' reason=AWS answered too many calls.')
    Add-NcNoteProblem $p $h $deploySentence $t0 $t1
    Add-NcLeasesKeptProblem $p $h $leasesBefore
    Add-NcNoIdProblem $p $r $log
    Write-HpProblems "K: ${sec}: repeated throttling ends after one retry, says what happened, and leaves the lease pending (plant cf1-no-throttle-retry)" $p
  }
}

if (Get-Selected 'K-older-review') {
  Invoke-HpInHome -Name "K: ${sec}: the review predates the throttled deploy" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $review = New-NcById (Get-NcStackId 1) 'REVIEW_IN_PROGRESS' -Old
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpNoStack $stack), $review, $review)
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      'ec2 describe-instances' = @((New-NcInstances @()))
      'cloudformation deploy' = @((New-HpStep '' "$ncThrottle`n" 254))
      'cloudformation describe-stack-events' = @((New-HpStep '{"StackEvents":[]}'))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
    }
    Set-NcScenario $h $s $aws
    $p = New-HpProblems
    $r = Invoke-NcProvision $h $s
    Add-HpRunProblems $p $r 1
    $calls = @(Get-HpCalls $s)
    $want = @($callStack, 'cloudformation deploy', $callEvents, $callStack)
    if ((@(Get-NcStackWork $calls) -join "`n") -cne ($want -join "`n")) { $p.Add('The run took an earlier review for its own') }
    if (-not $r.Stderr.Contains('The review could not be tied to this deploy.')) { $p.Add('The run did not explain why it left the review') }
    Add-NcNoIdProblem $p $r (Read-HpLog $h 'agentspace')
    Write-HpProblems "K: ${sec}: an older review after throttling is left alone (plant cf11-old-review)" $p
  }
}

# ==== L: what a later run can safely clear ==============================================================
# After names the expected stack work after the first describe-stacks by name. Cause is the failed
# run's note, or empty for a run that places its lease after removing the leftover.
function Test-NcLeftover($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.Name)" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $id = Get-NcStackId 1
    $initial = if ($C.Initial) { $C.Initial } else { New-NcById $id $C.Status }
    $confirmed = if ($C.Confirmed) { $C.Confirmed } else { New-NcById $id $C.Status }
    $afterWait = if ($C.Replacement) { $C.Replacement } else { New-HpNoStack $stack }
    $wait = if ($C.Wait) { $C.Wait } else { New-HpStep '' }
    $aws = @{
      'cloudformation describe-stacks' = @(
        $initial, $confirmed, $afterWait, (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
      'ec2 describe-instance-type-offerings' = @((Get-NcWholeOfferings))
      # Count no hosts at first. A successful creation then reads its running machine.
      'ec2 describe-instances' = @((New-NcInstances @()), (New-NcInstances @('us-east-2a')))
      'cloudformation deploy' = @((New-HpStep "deploy-out`n"))
      'cloudformation list-stack-resources' = @($C.Resources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @($wait)
    }
    Set-NcScenario $h $s $aws
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'

    $p = New-HpProblems
    Add-HpRunProblems $p $r $(if ($C.Cause) { 1 } else { 0 })
    $want = @($callStack) + @(foreach ($part in $C.After) {
        switch ($part) {
          'resources' { Get-NcCallResources $id }
          'describe' { Get-NcCallById $id }
          'delete' { Get-NcCallDelete $id }
          'wait' { Get-NcCallWait $id }
          'check' { $callStack }
          'deploy' { 'cloudformation deploy' }
        }
      })
    if ((@(Get-NcStackWork $calls) -join "`n") -cne ($want -join "`n")) { $p.Add("The stack work differs from the expected calls: $(Get-NcNames $calls)") }
    Add-NcRegionProblem $p $calls
    if ($C.Cause) {
      Add-NcNoteProblem $p $h "This host's setup failed: $($C.Cause)." $t0 $t1
      Add-NcLeasesKeptProblem $p $h $leasesBefore
      Add-NcFailedRecordProblem $p $h
      if ($C.Reason -and -not $r.Stderr.Contains($C.Reason)) { $p.Add('The run did not say why it left the stack') }
    } else {
      Add-NcReadyRecordProblem $p $h
      $lease = @(Read-HpLeases $h | Where-Object { $_['id'] -ceq $leaseId })
      if ($lease.Count -ne 1 -or $lease[0]['state'] -cne 'ready') { $p.Add('The lease is not ready after the leftover stack was cleared') }
      if (Test-Path -LiteralPath (Get-NcNotePath $h)) { $p.Add('A run-refused note was left by a run that ended well') }
    }
    Add-NcNoIdProblem $p $r $log
    Write-HpProblems "$($C.Key): ${sec}: $($C.Name) $($C.Tag)" $p
  }
}
$ncClearAndDeploy = @('resources', 'describe', 'delete', 'wait', 'check', 'deploy', 'check')
Test-NcLeftover @{
  Key = 'L-empty-review'; Name = 'An empty review stack left by an earlier run is removed by ID before a new host becomes ready'
  Status = 'REVIEW_IN_PROGRESS'; Resources = $ncEmptyResources; After = $ncClearAndDeploy
  Tag = '(plants nc7-review-counts-as-none, cf8-leftover-review-reused)'
}
Test-NcLeftover @{
  Key = 'L-deleted-rollback'; Name = 'A rollback stack with only deleted resources is removed by ID before a new host becomes ready'
  Status = 'ROLLBACK_COMPLETE'; Resources = (New-NcResources @('DELETE_COMPLETE', 'DELETE_COMPLETE')); After = $ncClearAndDeploy
  Tag = '(no plant: a positive case of the cleanup rule)'
}
Test-NcLeftover @{
  Key = 'L-live-review'; Name = 'A review stack with a live resource is left and no deploy is made'
  Status = 'REVIEW_IN_PROGRESS'; Resources = (New-NcResources @('CREATE_COMPLETE')); After = @('resources')
  Cause = 'stack-stuck'; Reason = 'The stack still has resources.'; Tag = '(plants cf3-live-resources, nc7-review-counts-as-none)'
}
Test-NcLeftover @{
  Key = 'L-live-rollback'; Name = 'A rollback stack with a retained resource beside a deleted one is left and no deploy is made'
  Status = 'ROLLBACK_COMPLETE'; Resources = (New-NcResources @('DELETE_COMPLETE', 'DELETE_SKIPPED')); After = @('resources')
  Cause = 'stack-stuck'; Reason = 'The stack still has resources.'; Tag = '(plant cf3-live-resources)'
}
Test-NcLeftover @{
  Key = 'L-list-denied'; Name = 'A review stack whose resources AWS does not allow the run to read is left and no deploy is made'
  Status = 'REVIEW_IN_PROGRESS'; Resources = (New-NcDenied 'ListStackResources'); After = @('resources')
  Cause = 'deploy'; Reason = "The stack's resources could not be read."; Tag = '(plants cf4-unreadable-resources, nc7-review-counts-as-none)'
}
Test-NcLeftover @{
  Key = 'L-list-unconfirmed'; Name = 'A successful resource call without a summary list does not authorize a delete or deploy'
  Status = 'ROLLBACK_COMPLETE'; Resources = (New-HpStep '{}'); After = @('resources')
  Cause = 'deploy'; Reason = "The stack's resources could not be read."; Tag = '(plant cf4-unreadable-resources)'
}
Test-NcLeftover @{
  Key = 'L-list-partial'; Name = 'An empty page with a continuation does not authorize a delete or deploy'
  Status = 'ROLLBACK_COMPLETE'
  Resources = (New-HpStep '{"StackResourceSummaries":[],"NextToken":"made-up-continuation"}'); After = @('resources')
  Cause = 'deploy'; Reason = "The stack's resources could not be read."; Tag = '(plant cf4-unreadable-resources)'
}
Test-NcLeftover @{
  Key = 'L-foreign'; Name = 'An existence check that returns the ARN of another named stack authorizes no other call'
  Initial = (New-NcById (Get-NcStackId 1 'agentspace-host-other') 'ROLLBACK_COMPLETE' $stack)
  Status = 'ROLLBACK_COMPLETE'; Resources = $ncEmptyResources; After = @()
  Cause = 'stack-stuck'; Reason = "The stack's name or ID does not match this host."; Tag = '(plant cf5-wrong-stack-identity)'
}
Test-NcLeftover @{
  Key = 'L-changed-id'; Name = 'A confirmation that returns another stack of the same name authorizes no delete or deploy'
  Confirmed = (New-NcById (Get-NcStackId 2)); Status = 'ROLLBACK_COMPLETE'
  Resources = $ncEmptyResources; After = @('resources', 'describe')
  Cause = 'stack-stuck'; Tag = '(plant cf5-wrong-stack-identity)'
}
Test-NcLeftover @{
  Key = 'L-missing-status'; Name = 'An incomplete confirmation is retryable and cannot authorize a delete'
  Confirmed = (New-NcById (Get-NcStackId 1) ''); Status = 'ROLLBACK_COMPLETE'
  Resources = $ncEmptyResources; After = @('resources', 'describe')
  Cause = 'deploy'; Reason = "The stack's status could not be read."; Tag = '(plant cf12-assume-status)'
}
Test-NcLeftover @{
  Key = 'L-changed-status'; Name = 'A stack that changed status while its resources were read is left and no deploy is made'
  Confirmed = (New-NcById (Get-NcStackId 1) 'CREATE_IN_PROGRESS'); Status = 'REVIEW_IN_PROGRESS'
  Resources = $ncEmptyResources; After = @('resources', 'describe')
  Cause = 'stack-stuck'; Tag = '(plants cf6-changed-stack-status, nc7-review-counts-as-none)'
}
Test-NcLeftover @{
  Key = 'L-wait-failed'; Name = 'A failed wait does not authorize a deploy after the requested deletion'
  Status = 'ROLLBACK_COMPLETE'; Resources = $ncEmptyResources; After = @('resources', 'describe', 'delete', 'wait')
  Wait = (New-HpStep '' (Get-NcWaitText (Get-NcStackId 1)) 255)
  Cause = 'deploy'; Reason = 'was not seen removed'; Tag = '(plant cf10-continue-after-wait-failure)'
}
Test-NcLeftover @{
  Key = 'L-replacement'; Name = 'A replacement stack under the same name after the wait authorizes no second delete or deploy'
  Replacement = (New-NcById (Get-NcStackId 2) 'CREATE_COMPLETE'); Status = 'ROLLBACK_COMPLETE'
  Resources = $ncEmptyResources; After = @('resources', 'describe', 'delete', 'wait', 'check')
  Cause = 'stack-stuck'; Tag = '(plant cf7-continue-after-replacement)'
}

# ==== M: offerings and prior shortages on the next run =================================================
if (Get-Selected 'M-previous-full') {
  Invoke-HpInHome -Name "M: ${sec}: a new run rereads offerings after a shortage" -Body {
    param($h, $s)
    Initialize-Nc $h -Leases @((New-NcLease))
    $id1 = Get-NcStackId 1
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpNoStack $stack), (New-NcById $id1))
      'ec2 describe-instance-type-offerings' = @((New-NcOfferings ([ordered]@{ 'us-east-2a' = $ladder })))
      'ec2 describe-instances' = @((New-NcInstances @()))
      'cloudformation deploy' = @((New-NcRefusedDeploy))
      'cloudformation describe-stack-events' = @((New-NcEvents -StackId $id1 -Reason (Get-NcSufficient $typeM 'us-east-2a')))
      'cloudformation list-stack-resources' = @($ncEmptyResources)
      'cloudformation delete-stack' = @((New-HpStep ''))
      'cloudformation wait' = @((New-HpStep ''))
    }
    Set-NcScenario $h $s $aws
    $p = New-HpProblems
    $t0 = [DateTime]::UtcNow
    $first = Invoke-NcProvision $h $s
    $t1 = [DateTime]::UtcNow
    Add-HpRunProblems $p $first 1
    Add-NcNoteProblem $p $h (Get-NcSentence $typeM @('us-east-2a')) $t0 $t1
    if ((@(Get-NcTried (Get-HpCalls $s)) -join ',') -cne 'us-east-2a') { $p.Add('The first run did not exhaust the only eligible zone') }

    $id2 = Get-NcStackId 2
    $id3 = Get-NcStackId 3
    $aws['cloudformation describe-stacks'] = @(
      (New-HpNoStack $stack), (New-NcById $id2), (New-HpNoStack $stack), (New-NcById $id3), (New-HpNoStack $stack),
      (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
    $aws['ec2 describe-instances'] = @((New-NcInstances @()), (New-NcInstances @('us-east-2a')))
    $aws['ec2 describe-instance-type-offerings'] = @((Get-NcWholeOfferings))
    $aws['cloudformation deploy'] = @((New-NcRefusedDeploy), (New-NcRefusedDeploy), (New-HpStep "deploy-out`n"))
    $aws['cloudformation describe-stack-events'] = @(
      (New-NcEvents -StackId $id2 -Reason (Get-NcSufficient $typeM 'us-east-2b')),
      (New-NcEvents -StackId $id3 -Reason (Get-NcSufficient $typeM 'us-east-2c')))
    Set-NcScenario $h $s $aws
    $second = Invoke-NcProvision $h $s
    $calls = @(Get-HpCalls $s)
    Add-HpRunProblems $p $second 0
    if ((@(Get-NcTried $calls) -join ',') -cne 'us-east-2b,us-east-2c,us-east-2a') { $p.Add('The second run did not try the newly offered zones before trying the previously full zone again') }
    Add-NcReadyRecordProblem $p $h
    Write-HpProblems "M: ${sec}: the next run rereads offerings and tries the previously full zone after the new candidates (plant cf9-forget-previous-full)" $p
  }
}

Exit-ConformanceRun
