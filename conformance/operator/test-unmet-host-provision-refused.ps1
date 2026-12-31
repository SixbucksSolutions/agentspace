#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what `provision` does when AWS refuses a host's stack, or the role that makes stacks cannot be
# taken (E1.16-T01-S02, card #0542; D215 R1 to R3, D216 P3 to P5; docs/operator.md, "provision"; docs/state.md, "The
# provisioning run's refused note" and "The provisioning run's log"), run through the test seam: the cause
# `stack-refused`, the log's lines, the removal of the run's own stack and the message. The lease CLI's reading of
# the note is ..\lease-cli\test-setup-cause-notes.ps1.
#
# A build older than this story's fails every result that expects the cause `stack-refused`, and passes every result
# that expects another cause. A build of the story MUST pass every result line.
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1, seeds the
# project `agentspace`'s host record, a lease state file and, for a creation, a regions.json whose us-east-2 network
# lists three zones with a made-up subnet each, and runs `provision` or `deploy`. The stand-in `aws` fails
# `cloudformation deploy` with a text given, and answers the stack's events as given. The stand-ins are used as they
# are: a refusal is only what the failed call prints, or what an event says. No stack, instance or zone is real, and
# nothing of this file has run against AWS.
#
# The events. AWS's events of two refused first creations of 2026-12-25 were read, those with a reason alone, and this
# file gives each of the two shapes event for event:
#   - A new host's stack: no `_FAILED` event. The refusal is on the stack's own ROLLBACK_IN_PROGRESS event.
#   - A stack with a queue and a topic (`agentspace-requests`): CREATE_FAILED on each, and then the stack's own
#     ROLLBACK_IN_PROGRESS. Here it is given under the host's stack name.
# The ROLLBACK_COMPLETE event, and the events with no reason, are this file's. Every other shape and text of an event
# or of a failed call here is made up, and an update's refusal was never met.
#
# The text `The role agentspace-stacks could not be taken: <reason>` is given here by the stand-in `aws`, as what the
# failed call prints. In a real run the operator's own runner writes and returns that text itself, when it cannot take
# the role (#0540). This file therefore shows what a run does with the text, and not that the runner gives it.
#
#   A. A creation refused in the stack's events, in both real shapes. The run's own stack is removed by its ID, and no
#      other zone is tried.
#   B. A creation refused in what `cloudformation deploy` prints, with no event of this try: no delete call. And one
#      whose events give a reason that is no refusal.
#   C. Each other text that counts as a refusal.
#   D. The role not taken.
#   E. A run after a refused, removed creation makes the stack again.
#   F. A refused creation whose stack is kept or not seen removed: the cause is still `stack-refused`.
#   G. A refused update: no delete call, and a rollback that failed too.
#   H. A creation that met no capacity whose `delete-stack` or wait is then refused.
#   I. What is no refusal, and keeps its cause.
#   J. A person's `deploy`.
#
# Each result's name ends in `(plants sr<k>-<name>, ...)`, naming each plant it MUST fail under, or in
# `(no plant: <why>)`. The plants are in docs/conformance.md, "E1.16-T01-S02's cases and plants".
#
# The stack's ID MUST NOT be logged or printed (D206 W7's design), so the results look for `:stack/`.
#
# No made-up text here holds the word the harness takes for a runtime error record in stderr, so the two AWS error
# codes that hold it are given in the stack's events alone, or without the code.
#
# SAFETY. As host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`, `scp` and
# `go`, and every write under the throwaway home. Every ID is made up, built from parts so that no source line holds
# one whole. A failure reason never quotes the program's output, an ID or a path.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-provision-refused.ps1 [-Case <wildcard>]
# The wildcard is matched against a case's key, the letter and the word that -Case's caller reads below.
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$stack = 'agentspace-host-agentspace'
$leaseId = '11111111-1111-4111-8111-111111111111'
$oldTime = '2026-01-01T00:00:00Z'
# linux/arm64's ladder, the column's C types and then the M and R types (D217 M2; the story's pin P5), and the types of
# the sizes the leases ask: `m` is c9g.xlarge, `l` c9g.2xlarge.
$ladder = @('c9g.large', 'c9g.xlarge', 'c9g.2xlarge', 'c9g.4xlarge', 'c9g.8xlarge', 'c9g.16xlarge', 'm9g.large', 'm9g.xlarge', 'm9g.2xlarge', 'm9g.4xlarge', 'm9g.8xlarge', 'm9g.16xlarge', 'r9g.large', 'r9g.xlarge', 'r9g.2xlarge', 'r9g.4xlarge', 'r9g.8xlarge', 'r9g.16xlarge')
$typeM = 'c9g.xlarge'
$typeL = 'c9g.2xlarge'
$zones = @('us-east-2a', 'us-east-2b', 'us-east-2c')
$deployFailed = 'Stack deploy failed; see the stack events in the console.'
$remedy = "Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'."
$refusedMessage = "AWS refused stack '$stack'. $remedy"
$roleMessage = "The role agentspace-stacks could not be taken for stack '$stack'. $remedy"
$refusedSentence = "This host's setup failed: stack-refused."
$deploySentence = "This host's setup failed: deploy."

# ---- The texts ----
$requestId = '(Service: Ec2, Status Code: 403, Request ID: 00000000-0000-0000-0000-000000000000)'
# The two texts met on 2026-12-25, as the events gave them: the queue's and the topic's, and a new host's stack's own.
$tokenWords = 'The security token included in the request is invalid'
$permissionWords = "User doesn't have permission to call ec2:DescribeSubnets"
$hostRefusal = "AccessDenied. $permissionWords. Rollback requested by user."
$queueRollback = 'The following resource(s) failed to create: [Queue, Topic]. Rollback requested by user.'
# Made up, for a `_FAILED` event of an instance's stack: the permission phrase alone.
$permissionEvent = "Resource handler returned message: `"$permissionWords $requestId`""
# What a failed deploy prints that says nothing of why: the AWS CLI's own line for a stack that failed.
$seeEvents = 'Failed to create/update the stack. Run the following command to fetch the list of events leading up to the failure'
# P3's text, with a made-up reason that holds no other text of a refusal.
$roleText = 'The role agentspace-stacks could not be taken: Made up: the role has no trust for this caller'
$vcpuText = 'You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. Please visit http://aws.amazon.com/contact-us/ec2-request to request an adjustment to this limit.'
$capEvent = "Resource handler returned message: `"InsufficientInstanceCapacity $requestId`""

function Get-Selected([string]$Key) { $Key -like $Case }

# ---- Made-up identifiers, in AWS's shapes ----
function New-RsId([string]$Prefix, [string]$Tail) { $Prefix + '-' + $Tail }
$rsVpc = New-RsId 'vpc' '0e0e0e0e0e0e0e0e3'
$rsSubnets = @{
  'us-east-2a' = (New-RsId 'subnet' '0f0f0f0f0f0f0f0a3'); 'us-east-2b' = (New-RsId 'subnet' '0f0f0f0f0f0f0f0b3')
  'us-east-2c' = (New-RsId 'subnet' '0f0f0f0f0f0f0f0c3')
}
# The ID of the stack of the try $N.
function Get-RsStackId([int]$N) {
  'arn:aws:cloudformation:us-east-2:' + ('0' * 12) + ':stack/' + $stack + '/00000000-0000-0000-0000-' + ('{0:d12}' -f $N)
}

# ---- The answers ----
# The events of one stack, given oldest first and answered newest first, as AWS does. A row is a kind, a status and a
# reason: `own` is the stack's own event, `nested` a nested stack's, and any other kind a resource's type. The events
# are stamped after now, and -Old ones hours before, so that they are an earlier operation's.
function New-RsStackEvents {
  param([Parameter(Mandatory)][object[]]$Rows, [switch]$Old)
  $id = Get-RsStackId 1
  $at = if ($Old) { [DateTime]::UtcNow.AddHours(-6) } else { [DateTime]::UtcNow.AddMinutes(10) }
  $stamp = $at.ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
  $events = @(foreach ($r in $Rows) {
      $own = $r[0] -ceq 'own'
      $nested = $r[0] -ceq 'nested'
      $e = [ordered]@{
        StackId = $id; LogicalResourceId = $(if ($own) { $stack } elseif ($nested) { 'Nested' } else { ($r[0] -split '::')[-1] })
        PhysicalResourceId = $(if ($own) { $id } else { 'made-up-resource' })
        ResourceType = $(if ($own -or $nested) { 'AWS::CloudFormation::Stack' } else { $r[0] })
        ResourceStatus = $r[1]; Timestamp = $stamp
      }
      if ($r[2]) { $e['ResourceStatusReason'] = $r[2] }
      $e
    })
  [array]::Reverse($events)
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ StackEvents = $events })
}
# The first real shape: a new host's stack, with no `_FAILED` event.
function New-RsHostEvents([string]$Text = $hostRefusal) {
  New-RsStackEvents -Rows @(
    @('own', 'REVIEW_IN_PROGRESS', 'User Initiated'), @('own', 'CREATE_IN_PROGRESS', 'User Initiated'),
    @('own', 'ROLLBACK_IN_PROGRESS', $Text), @('own', 'ROLLBACK_COMPLETE', ''))
}
# The second real shape: the queue and the topic fail, each with the text, and then the stack rolls back.
function New-RsQueueEvents([string]$Text = $tokenWords) {
  New-RsStackEvents -Rows @(
    @('own', 'REVIEW_IN_PROGRESS', 'User Initiated'), @('own', 'CREATE_IN_PROGRESS', 'User Initiated'),
    @('AWS::SNS::Topic', 'CREATE_IN_PROGRESS', ''), @('AWS::SQS::Queue', 'CREATE_IN_PROGRESS', ''),
    @('AWS::SNS::Topic', 'CREATE_FAILED', $Text), @('AWS::SQS::Queue', 'CREATE_FAILED', $Text),
    @('own', 'ROLLBACK_IN_PROGRESS', $queueRollback), @('own', 'ROLLBACK_COMPLETE', ''))
}
# Made up: one operation whose instance fails with $Reason, a creation or, with -Begin UPDATE_IN_PROGRESS, an update.
# -RollbackFailed leaves the stack's newest own event UPDATE_ROLLBACK_FAILED.
function New-RsEvents {
  param([Parameter(Mandatory)][string]$Reason, [string]$Begin = 'CREATE_IN_PROGRESS', [switch]$Old, [switch]$RollbackFailed)
  $verb = if ($Begin -ceq 'CREATE_IN_PROGRESS') { 'CREATE' } else { 'UPDATE' }
  $rows = @(
    @('own', $Begin, 'User Initiated'), @('AWS::EC2::Instance', "${verb}_IN_PROGRESS", ''),
    @('AWS::EC2::Instance', "${verb}_FAILED", $Reason))
  if ($RollbackFailed) {
    $rows += , @('own', 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].')
    $rows += , @('AWS::EC2::Instance', 'UPDATE_FAILED', 'Made up: the rollback could not start the instance.')
    $rows += , @('own', 'UPDATE_ROLLBACK_FAILED', 'The following resource(s) failed to update: [Instance].')
  } elseif ($verb -ceq 'CREATE') {
    $rows += , @('own', 'ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to create: [Instance].')
    $rows += , @('own', 'ROLLBACK_COMPLETE', '')
  } else {
    $rows += , @('own', 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].')
    $rows += , @('own', 'UPDATE_ROLLBACK_COMPLETE', '')
  }
  New-RsStackEvents -Rows $rows -Old:$Old
}
# Made up: an update with no `_FAILED` event, whose stack's own UPDATE_ROLLBACK_IN_PROGRESS holds $Text.
function New-RsUpdateRollbackEvents([Parameter(Mandatory)][string]$Text) {
  New-RsStackEvents -Rows @(
    @('own', 'UPDATE_IN_PROGRESS', 'User Initiated'), @('own', 'UPDATE_ROLLBACK_IN_PROGRESS', $Text),
    @('own', 'UPDATE_ROLLBACK_COMPLETE', ''))
}
# The answer of a read of the events of a stack that was never made.
function New-RsNoEvents { New-HpStep '' "An error occurred (ValidationError) when calling the DescribeStackEvents operation: Stack [$stack] does not exist" 254 }
# The answer of the read of a stack by its ID.
function New-RsById([string]$Status = 'ROLLBACK_COMPLETE') {
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Stacks = @([ordered]@{ StackId = (Get-RsStackId 1); StackName = $stack; StackStatus = $Status }) })
}
# Every zone offers every size of the ladder.
function Get-RsOfferings {
  $items = @(foreach ($z in $zones) { foreach ($t in $ladder) { [ordered]@{ InstanceType = $t; LocationType = 'availability-zone'; Location = $z } } })
  New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = $items }))
}
function Get-RsNoInstances { New-HpStep '{"Reservations":[]}' }
# One running instance, launched long ago, which serves the count of a creation and the reads of the start.
function Get-RsRunning {
  $i = [ordered]@{ InstanceId = $script:HpHostId; State = [ordered]@{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; InstanceType = $typeM; Placement = [ordered]@{ AvailabilityZone = 'us-east-2a' } }
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Reservations = @([ordered]@{ Instances = @($i) }) }))
}
# A deploy that fails, printing $Text on stderr. The text ends with a line feed, as the AWS CLI's does.
function New-RsDeploy([AllowEmptyString()][string]$Text) { New-HpStep '' $(if ($Text) { "$Text`n" } else { '' }) 255 }
# AWS's own text of a refused call, naming $What.
function Get-RsDeniedText([string]$Operation, [string]$What) { "An error occurred (AccessDenied) when calling the $Operation operation: conformance-marker-denied for $What" }

# ---- The seeds ----
function Set-RsRegions($H) {
  $subnets = @(foreach ($z in $zones) { [ordered]@{ zone = $z; subnet = $rsSubnets[$z] } })
  $doc = [ordered]@{ version = 0; current = 'us-east-2'; networks = @([ordered]@{ region = 'us-east-2'; vpc = $rsVpc; subnets = $subnets }) }
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace/regions.json') -Text ((ConvertTo-Json -Compress -Depth 8 -InputObject $doc) + "`n")
}
function New-RsLease([string]$Size = 'm') { $r = New-HpLeaseRecord -Id $leaseId; $r['size'] = $Size; $r }
# The host `agentspace` in $State, one pending lease, and a network unless -NoNetwork.
function Initialize-Rs {
  param($H, [string]$State = 'creating', [string]$Size = 'm', [switch]$NoNetwork)
  $id = if ($State -ceq 'ready') { $script:HpHostId } else { '' }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' $State $id $oldTime)))
  Set-HpLeases $H @((New-RsLease $Size))
  if (-not $NoNetwork) { Set-RsRegions $H }
}
function Set-RsScenario($H, $S, [hashtable]$Aws, [object[]]$Rules = @()) {
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $Aws; rules = $Rules }
}
# The answers of a creation whose deploy fails. A second deploy, which there MUST NOT be, succeeds, so that a run
# that tries another zone is seen.
function Get-RsCreation {
  param($Deploy, $Events, $Exist = (New-HpNoStack $stack), $ById = (New-RsById), $Delete = (New-HpStep ''), $Wait = (New-HpStep ''))
  @{
    'cloudformation describe-stacks' = @($Exist, $ById, (New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM))
    'ec2 describe-instance-type-offerings' = @((Get-RsOfferings))
    'ec2 describe-instances' = @((Get-RsNoInstances))
    'cloudformation deploy' = @($Deploy, (New-HpStep "deploy-out`n"))
    'cloudformation describe-stack-events' = @($Events)
    'cloudformation list-stack-resources' = @((New-HpStep '{"StackResourceSummaries":[]}'))
    'cloudformation delete-stack' = @($Delete)
    'cloudformation wait' = @($Wait)
  }
}
function Invoke-RsProvision($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 180 }

# ---- The calls, as texts with the region and the output form taken out ----
function Get-RsText($Call) {
  if ($Call['kind'] -cne 'aws') { return [string]$Call['kind'] }
  if ((Get-HpCallName $Call) -ceq 'aws cloudformation deploy') { return 'cloudformation deploy' }
  $a = @($Call['a'])
  $out = [System.Collections.Generic.List[string]]::new()
  for ($i = 0; $i -lt $a.Count; $i++) {
    if ($a[$i] -cin '--region', '--output') { $i++; continue }
    $out.Add([string]$a[$i])
  }
  $out -join ' '
}
function Get-RsNames($Calls) { (@($Calls | ForEach-Object { (Get-HpCallName $_) -replace '^aws ', '' })) -join ', ' }
$callStack = "cloudformation describe-stacks --stack-name $stack"
$callOfferings = "ec2 describe-instance-type-offerings --location-type availability-zone --filters Name=instance-type,Values=$($ladder -join ',')"
$stateFilter = 'Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped'
$callCount = "ec2 describe-instances --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* $stateFilter"
$callImage = "ssm get-parameter --name $($script:HpArmImageParameter)"
# The one read of what the region's new hosts share that a creation makes, after its image's (#0646).
$callShared = 'cloudformation describe-stacks --stack-name agentspace-shared'
$callEvents = "cloudformation describe-stack-events --stack-name $stack --max-items 100 --cli-connect-timeout 5 --cli-read-timeout 10"
$callById = "cloudformation describe-stacks --stack-name $(Get-RsStackId 1)"
$callList = "cloudformation list-stack-resources --stack-name $(Get-RsStackId 1)"
$callDelete = "cloudformation delete-stack --stack-name $(Get-RsStackId 1)"
$callWait = "cloudformation wait stack-delete-complete --stack-name $(Get-RsStackId 1)"
$head = @($callStack, $callOfferings, $callCount, $callImage, $callShared, 'cloudformation deploy', $callEvents)
# The calls are exactly $Want, in order.
function Add-RsCallsProblem($P, $Calls, [string[]]$Want, [string]$What) {
  $got = @($Calls | ForEach-Object { Get-RsText $_ })
  if (($got -join "`n") -cne ($Want -join "`n")) { $P.Add("The calls are not $What; the calls: $(Get-RsNames $Calls)") }
}
# Exactly one deploy, and no call that removes a stack.
function Add-RsNoRemovalProblem($P, $Calls) {
  $names = @($Calls | ForEach-Object { Get-HpCallName $_ })
  if (@($names | Where-Object { $_ -ceq 'aws cloudformation deploy' }).Count -ne 1) { $P.Add("There is not exactly one cloudformation deploy; the calls: $(Get-RsNames $Calls)") }
  if (@($names | Where-Object { $_ -cin 'aws cloudformation delete-stack', 'aws cloudformation wait' }).Count -gt 0) { $P.Add("A delete-stack or a wait was made; the calls: $(Get-RsNames $Calls)") }
}

# ---- What a run left ----
function Get-RsShape($Lines) { (@($Lines | ForEach-Object { "$($_.Step) $($_.Outcome)" })) -join ',' }
function Add-RsShapeProblem($P, $Log, [string]$Want) {
  $got = Get-RsShape $Log.Lines
  if ($got -cne $Want) { $P.Add("The log's lines are not: $Want. Found: $got") }
}
# The rest of the lines of one step and outcome, in order, are exactly those of $Want.
function Add-RsRestProblem($P, $Log, [string]$Outcome, [string[]]$Want) {
  $got = @($Log.Lines | Where-Object { $_.Step -ceq 'deploy' -and $_.Outcome -ceq $Outcome } | ForEach-Object { $_.Rest })
  if (($got -join "`n") -cne ($Want -join "`n")) { $P.Add("The deploy $Outcome lines do not end as the design says: $($got.Count) lines, not $($Want.Count), or one differs") }
}
function Add-RsNoteProblem($P, $H, [string]$Sentence, [DateTime]$From, [DateTime]$To) {
  $f = Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused'
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { $P.Add("No run-refused note is in the host's folder, not one that says: $Sentence"); return }
  $bytes = [IO.File]::ReadAllBytes($f)
  $text = [Text.Encoding]::UTF8.GetString($bytes)
  $time = if ($text.Length -ge 20) { $text.Substring(0, 20) } else { '' }
  if ($time -cnotmatch $script:HpTimeForm) { $P.Add('The note does not start with a UTC time'); return }
  if (-not (Test-HpSameBytes $bytes ([Text.UTF8Encoding]::new($false).GetBytes("$time $Sentence`n")))) { $P.Add("The note is not, byte for byte, the time, a space, '$Sentence' and one line feed") }
  if (-not (Test-HpTimeBetween $time $From $To)) { $P.Add('The note''s time is not the run''s') }
}
function Add-RsLastLineProblem($P, $Run, [string]$Message) {
  $lines = Get-HpLines $Run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $Message") { $P.Add("The last line of stderr is not: agentspace: $Message") }
}
# The text is on stderr in one line: the failed call's own, which nothing prints again.
# Get-HpLines gives its lines as one object, so it MUST stand in parentheses where it is piped (#0597).
function Add-RsPrintedOnceProblem($P, $Run, [string]$Text) {
  $n = @((Get-HpLines $Run.Stderr) | Where-Object { $_.Contains($Text) }).Count
  if ($n -ne 1) { $P.Add("The failed call's text is in $n lines of stderr, not one") }
}
function Add-RsNoIdProblem($P, $Run, $Log) {
  $logText = if ($null -ne $Log.Bytes) { [Text.Encoding]::UTF8.GetString($Log.Bytes) } else { '' }
  if ($logText.Contains(':stack/')) { $P.Add('The provisioning log holds a stack''s ID') }
  if ($Run.Stderr.Contains(':stack/') -or $Run.Stdout.Contains(':stack/')) { $P.Add('The run printed a stack''s ID') }
}
# The record: a creation that made no host is failed with no instance, and a host that was ready stays ready.
function Add-RsRecordProblem($P, $H, [string]$State) {
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec) { $P.Add('The record is gone'); return }
  if ($rec['state'] -cne $State) { $P.Add("The record's state is '$($rec['state'])', not $State") }
  if ($State -ceq 'failed' -and ($rec.ContainsKey('instance_id') -or $rec.ContainsKey('instance_type'))) { $P.Add('The record holds an instance ID or type, though the run made no host') }
}
function Add-RsLeaseKeptProblem($P, $H, $Before) {
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $H)) $Before)) { $P.Add('The lease state file changed: the lease was not left pending, with no reason added') }
}
# One run of `provision`, and what it saw and left.
function Invoke-RsRun($H, $S) {
  $before = Get-HpFileBytes (Get-HpLeasesFile $H)
  $t0 = [DateTime]::UtcNow
  $r = Invoke-RsProvision $H $S
  $t1 = [DateTime]::UtcNow
  [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $S); Log = (Read-HpLog $H 'agentspace'); From = $t0; To = $t1; Leases = $before }
}

# ==== A to D and F: one refused run, four results =======================================================
# $C: Key, N, and
#   Aws      a scriptblock that gives the stand-in's answers;
#   State    'creating' (a creation, with a network of three zones) or 'ready' (an update, with a lease of size l);
#   Calls    the calls, in order; or none, for a case that only asks for one deploy and no removal;
#   Shape    the log's lines;
#   Reason   the `deploy aws` line's reason;
#   Kept, Unremoved   the reason of that line, or none where there is no such line;
#   Removed  whether there is one `deploy removed` line;
#   Message  the run's message and the `deploy failed` line's reason;
#   Sentence the note's sentence;
#   PrintedOnce   a text that MUST be on stderr in one line alone, for the role;
#   CallTag, OutTag, LogTag, NoteTag   the end of each result's name.
function Test-RsRefused($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    $update = $C.ContainsKey('State') -and $C.State -ceq 'ready'
    if ($update) { Initialize-Rs $h -State 'ready' -Size 'l' -NoNetwork } else { Initialize-Rs $h }
    Set-RsScenario $h $s (& $C.Aws)
    $got = Invoke-RsRun $h $s
    $message = if ($C.ContainsKey('Message')) { $C.Message } else { $refusedMessage }
    $sentence = if ($C.ContainsKey('Sentence')) { $C.Sentence } else { $refusedSentence }
    $type = if ($update) { $typeL } else { $typeM }
    $pre = "$($C.Key): ${sec}: $($C.N):"

    $p = New-HpProblems
    if ($C.ContainsKey('Calls')) { Add-RsCallsProblem $p $got.Calls $C.Calls 'those the design gives for this try, with nothing after' }
    else { Add-RsNoRemovalProblem $p $got.Calls }
    $what = if ($C.ContainsKey('CallsSay')) { $C.CallsSay } elseif ($update) { 'the existence check, the deploy and the read of its events, with no delete-stack' } elseif ($C.ContainsKey('Removed')) { 'one try in one zone, whose own stack is read, deleted and waited for by its ID, with no second deploy' } else { 'one try in one zone, with no delete-stack and no second deploy' }
    Write-HpProblems "$pre $what $($C.CallTag)" $p

    $p = New-HpProblems
    Add-HpRunProblems $p $got.Run 1
    Add-RsLastLineProblem $p $got.Run $message
    if ($C.ContainsKey('PrintedOnce')) { Add-RsPrintedOnceProblem $p $got.Run $C.PrintedOnce }
    Write-HpProblems "$pre exit 1, $(if ($C.ContainsKey('PrintedOnce')) { 'the failed call''s text is on stderr once, ' })and the last line of stderr is the message the design gives, word for word $($C.OutTag)" $p

    $p = New-HpProblems
    Add-RsShapeProblem $p $got.Log $C.Shape
    Add-RsRestProblem $p $got.Log 'aws' @(if ($C.ContainsKey('Reason')) { " reason=$($C.Reason)" })
    Add-RsRestProblem $p $got.Log 'refused' @(if ($C.Shape.Contains('deploy refused')) { " stack=$stack" })
    Add-RsRestProblem $p $got.Log 'removed' @(if ($C.ContainsKey('Removed')) { " stack=$stack" })
    Add-RsRestProblem $p $got.Log 'kept' @(if ($C.ContainsKey('Kept')) { " stack=$stack reason=$($C.Kept)" })
    Add-RsRestProblem $p $got.Log 'unremoved' @(if ($C.ContainsKey('Unremoved')) { " stack=$stack reason=$($C.Unremoved)" })
    Add-RsRestProblem $p $got.Log 'failed' @(" type=$type reason=$message")
    Add-RsNoIdProblem $p $got.Run $got.Log
    Write-HpProblems "$pre the log's lines are $($C.Shape), each with its fields, and no line or output holds the stack's ID $($C.LogTag)" $p

    $p = New-HpProblems
    Add-RsNoteProblem $p $h $sentence $got.From $got.To
    Add-RsLeaseKeptProblem $p $h $got.Leases
    Add-RsRecordProblem $p $h $(if ($update) { 'ready' } else { 'failed' })
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held') }
    Write-HpProblems "$pre the note reads '$sentence', the lease stays pending with no reason added, the record is $(if ($update) { 'still ready' } else { 'failed' }) and provision.lock is released $($C.NoteTag)" $p
  }
}

$shapeRemoved = 'run begun,deploy aws,deploy refused,deploy removed,deploy failed'
$shapeNothing = 'run begun,deploy aws,deploy refused,deploy failed'
$removal = @($callById, $callList, $callDelete, $callWait)

# ---- A: refused in the stack's events, in the two real shapes ----
Test-RsRefused @{
  Key = 'A-events-host'; N = 'a new host''s creation refused on the stack''s own rollback event, with no _FAILED event'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents) }
  Calls = $head + $removal; Shape = $shapeRemoved; Reason = $hostRefusal; Removed = $true
  CallTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr10-next-zone-tried)'
  OutTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr9-any-failure-refused, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
}
Test-RsRefused @{
  Key = 'A-events-queue'; N = 'a creation whose queue and topic fail with the security token invalid'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsQueueEvents) }
  Calls = $head + $removal; Shape = $shapeRemoved; Reason = $tokenWords; Removed = $true
  CallTag = '(plants sr3-event-unread, sr5-token-unread, sr7-stack-left, sr10-next-zone-tried)'
  OutTag = '(plants sr3-event-unread, sr5-token-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr3-event-unread, sr5-token-unread, sr7-stack-left, sr9-any-failure-refused, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr5-token-unread, sr10-next-zone-tried)'
}

# ---- B: refused in what the deploy prints ----
# The events are an older operation's, or there are none, so there is no reason of this try: the reason logged is the
# call's own text.
Test-RsRefused @{
  Key = 'B-print-token'; N = 'a creation refused in what the deploy prints, the security token invalid, with no event of this try'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy "An error occurred (ValidationError) when calling the CreateChangeSet operation: $tokenWords") -Events (New-RsEvents -Reason 'Made up: an older failure.' -Old) }
  Calls = $head; Shape = $shapeNothing; Reason = "An error occurred (ValidationError) when calling the CreateChangeSet operation: $tokenWords"
  CallTag = '(plants sr10-next-zone-tried)'
  OutTag = '(plants sr2-print-unread, sr5-token-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr2-print-unread, sr5-token-unread, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr2-print-unread, sr5-token-unread, sr10-next-zone-tried)'
}
Test-RsRefused @{
  Key = 'B-print-permission'; N = 'a creation refused in what the deploy prints, no permission to call, with no event at all'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $permissionWords) -Events (New-RsNoEvents) }
  Calls = $head; Shape = $shapeNothing; Reason = $permissionWords
  CallTag = '(plants sr10-next-zone-tried)'
  OutTag = '(plants sr2-print-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr2-print-unread, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr2-print-unread, sr10-next-zone-tried)'
}
Test-RsRefused @{
  Key = 'B-print-other-event'; N = 'a creation refused in what the deploy prints, whose events give a reason that is no refusal, which is not the one logged'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $permissionWords) -Events (New-RsEvents -Reason 'Resource creation cancelled') }
  Calls = $head + $removal; Shape = $shapeRemoved; Reason = $permissionWords; Removed = $true
  CallTag = '(plants sr2-print-unread, sr7-stack-left, sr10-next-zone-tried)'
  OutTag = '(plants sr2-print-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr2-print-unread, sr7-stack-left, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr2-print-unread, sr10-next-zone-tried)'
}

# ==== C: each other text that counts ====================================================================
# $C: Key, N, Text, InEvents (given in the stack's events and not printed), and Tag.
function Test-RsWord($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    Initialize-Rs $h
    $aws = if ($C.ContainsKey('InEvents')) { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsQueueEvents $C.Text) }
    else { Get-RsCreation -Deploy (New-RsDeploy $C.Text) -Events (New-RsNoEvents) }
    Set-RsScenario $h $s $aws
    $got = Invoke-RsRun $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $got.Run 1
    Add-RsLastLineProblem $p $got.Run $refusedMessage
    Add-RsNoteProblem $p $h $refusedSentence $got.From $got.To
    Add-RsRestProblem $p $got.Log 'refused' @(" stack=$stack")
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): the run's message, the deploy refused line and the note's cause stack-refused $($C.Tag)" $p
  }
}
$printedTag = '(plants sr1-cause-stays-deploy, sr2-print-unread, sr10-next-zone-tried, sr18-no-refused-line)'
Test-RsWord @{ Key = 'C-access-denied'; N = 'AccessDenied, printed by the deploy'; Text = 'An error occurred (AccessDenied) when calling the CreateChangeSet operation: conformance-marker-denied'; Tag = $printedTag }
Test-RsWord @{ Key = 'C-unauthorized'; N = 'UnauthorizedOperation, printed by the deploy'; Text = 'An error occurred (UnauthorizedOperation) when calling the CreateChangeSet operation: conformance-marker-denied'; Tag = $printedTag }
Test-RsWord @{ Key = 'C-client-token'; N = 'InvalidClientTokenId, printed by the deploy'; Text = 'An error occurred (InvalidClientTokenId) when calling the CreateChangeSet operation: conformance-marker-denied'; Tag = $printedTag }
Test-RsWord @{
  Key = 'C-unrecognized'; N = 'UnrecognizedClientException, in the stack''s events'; InEvents = $true
  Text = "Made up: conformance-marker (Service: Sqs, Error Code: UnrecognizedClientException)"
  Tag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr10-next-zone-tried, sr18-no-refused-line)'
}
$expiredTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr5-token-unread, sr10-next-zone-tried, sr18-no-refused-line)'
# The third form of the token's text is a phrase of its own, which `sr5` leaves.
$hasExpiredTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr10-next-zone-tried, sr18-no-refused-line)'
Test-RsWord @{ Key = 'C-is-expired'; N = 'the security token is expired, in the stack''s events'; InEvents = $true; Text = 'The security token included in the request is expired'; Tag = $expiredTag }
Test-RsWord @{ Key = 'C-has-expired'; N = 'the security token has expired, in the stack''s events'; InEvents = $true; Text = 'The security token included in the request has expired'; Tag = $hasExpiredTag }
Test-RsWord @{ Key = 'C-is-not-authorized'; N = '"is not authorized to perform", printed by the deploy'; Text = 'User: made-up-user is not authorized to perform: cloudformation:CreateChangeSet'; Tag = $printedTag }
Test-RsWord @{ Key = 'C-not-authorized-op'; N = '"not authorized to perform this operation", printed by the deploy'; Text = 'You are not authorized to perform this operation.'; Tag = $printedTag }

# ---- D: the role not taken ----
# The deploy was never made, so the run MUST NOT read the events: here they tell of a stack that somebody else's
# creation left in the same seconds, which MUST be neither read nor removed. The reason is in the log alone: the
# message names the stack, and the text is on stderr once, as the failed call printed it.
Test-RsRefused @{
  Key = 'D-role'; N = 'the role that makes stacks cannot be taken'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $roleText) -Events (New-RsHostEvents) }
  Calls = @($head | Where-Object { $_ -cne $callEvents })
  Shape = $shapeNothing; Reason = $roleText; Message = $roleMessage; PrintedOnce = $roleText
  CallsSay = 'one deploy, in one zone, with no read of the events and no delete-stack'
  CallTag = '(plants sr10-next-zone-tried, sr20-role-events-read)'
  OutTag = '(plants sr2-print-unread, sr4-role-unread, sr10-next-zone-tried, sr15-role-told-as-refusal)'
  LogTag = '(plants sr2-print-unread, sr4-role-unread, sr10-next-zone-tried, sr15-role-told-as-refusal, sr18-no-refused-line, sr20-role-events-read)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr2-print-unread, sr4-role-unread, sr10-next-zone-tried)'
}

# ==== E: the next run ===================================================================================
if (Get-Selected 'E-next-run') {
  Invoke-HpInHome -Name "E: ${sec}: a run after a refused, removed creation" -Body {
    param($h, $s)
    Initialize-Rs $h
    Set-RsScenario $h $s (Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents))
    $first = Invoke-RsRun $h $s
    # What AWS would hold now: no stack after the delete of its ID, and else the rolled back one, which a deploy
    # cannot update.
    $deleted = @($first.Calls | ForEach-Object { Get-RsText $_ } | Where-Object { $_ -ceq $callDelete }).Count -eq 1
    $aws = Get-RsCreation -Deploy (New-HpStep "deploy-out`n") -Events (New-RsNoEvents)
    if ($deleted) { $aws['cloudformation describe-stacks'] = @((New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId $typeM)) }
    else {
      $aws['cloudformation describe-stacks'] = @((New-HpStack $stack 'ROLLBACK_COMPLETE'))
      $aws['cloudformation deploy'] = @((New-RsDeploy 'An error occurred (ValidationError) when calling the CreateChangeSet operation: Stack is in ROLLBACK_COMPLETE state and can not be updated.'))
    }
    $aws['ec2 describe-instances'] = @((Get-RsRunning))
    Set-RsScenario $h $s $aws @()
    $next = Invoke-RsRun $h $s

    $p = New-HpProblems
    Add-HpRunProblems $p $first.Run 1
    if (-not $deleted) { $p.Add('The first run did not delete its stack by its ID') }
    Add-HpRunProblems $p $next.Run 0
    $deploys = @($next.Calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation deploy' })
    if ($deploys.Count -ne 1) { $p.Add("The next run made $($deploys.Count) deploys, not one") }
    elseif (@($deploys[0]['a'] | Where-Object { $_ -clike 'ImageId=*' }).Count -ne 1) { $p.Add('The next run''s deploy does not pass the parameters of a creation') }
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $script:HpHostId) { $p.Add('The host is not recorded ready with its instance') }
    $lease = @(Read-HpLeases $h | Where-Object { $_['id'] -ceq $leaseId })
    if ($lease.Count -ne 1 -or $lease[0]['state'] -cne 'ready') { $p.Add('The lease is not ready') }
    if (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $h 'agentspace') 'run-refused')) { $p.Add('The note is still there after the run that ended well') }
    Write-HpProblems "E: ${sec}: a run after a refused, removed creation makes the stack again with a creation's parameters, records the host ready, places the lease and removes the note (plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left)" $p
  }
}

# ---- F: a stack that MUST NOT be removed, or is not seen removed ----
$deletedText = Get-RsDeniedText 'DeleteStack' (Get-RsStackId 1)
Test-RsRefused @{
  Key = 'F-there-before'; N = 'a refused creation whose stack has since been replaced'
  Aws = {
    $other = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Stacks = @(@{ StackId = (Get-RsStackId 2); StackName = $stack; StackStatus = 'ROLLBACK_COMPLETE' }) })
    Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents) -ById $other
  }
  Calls = $head + @($callById); Shape = 'run begun,deploy aws,deploy refused,deploy kept,deploy failed'; Reason = $hostRefusal
  Kept = "The stack's ID did not answer with that same stack."
  CallTag = '(plants sr10-next-zone-tried)'
  OutTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr9-any-failure-refused, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
}
Test-RsRefused @{
  Key = 'F-status'; N = 'a refused creation whose stack is not ROLLBACK_COMPLETE'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents) -ById (New-RsById 'ROLLBACK_FAILED') }
  Calls = $head + @($callById); Shape = 'run begun,deploy aws,deploy refused,deploy kept,deploy failed'; Reason = $hostRefusal
  Kept = 'The stack is not ROLLBACK_COMPLETE.'; CallsSay = 'one try, the read of its stack by its ID, and no delete-stack'
  CallTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr10-next-zone-tried)'
  OutTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr9-any-failure-refused, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
}
Test-RsRefused @{
  Key = 'F-delete-refused'; N = 'a refused creation whose delete-stack is refused too'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents) -Delete (New-HpStep '' $deletedText 254) }
  Calls = $head + @($callById, $callList, $callDelete); Shape = 'run begun,deploy aws,deploy refused,deploy unremoved,deploy failed'; Reason = $hostRefusal
  Unremoved = (Get-RsDeniedText 'DeleteStack' $stack); CallsSay = 'one try, the one delete-stack of its ID, and no wait'
  CallTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr10-next-zone-tried)'
  OutTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
  LogTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr7-stack-left, sr9-any-failure-refused, sr10-next-zone-tried, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr6-rollback-event-unread, sr10-next-zone-tried)'
}

# ---- G: a refused update ----
# An update of a ready host reads that host's instance, by the ID its record holds, right before the deploy (D252 A6).
$updateCalls = @($callStack, "ec2 describe-instances --instance-ids $($script:HpHostId)", 'cloudformation deploy', $callEvents)
$updateExisting = {
  param($Deploy, $Events)
  @{
    'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_COMPLETE' $script:HpHostId $typeM))
    'cloudformation deploy' = @($Deploy)
    'cloudformation describe-stack-events' = @($Events)
  }
}
Test-RsRefused @{
  Key = 'G-update'; N = 'a resize refused in the stack''s events'; State = 'ready'
  Aws = { & $updateExisting (New-RsDeploy $seeEvents) (New-RsEvents -Reason $permissionEvent -Begin 'UPDATE_IN_PROGRESS') }
  Calls = $updateCalls; Shape = $shapeNothing; Reason = $permissionEvent
  CallTag = '(plant sr8-update-removed)'
  OutTag = '(plants sr3-event-unread)'
  LogTag = '(plants sr3-event-unread, sr9-any-failure-refused, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread)'
}
Test-RsRefused @{
  Key = 'G-update-rollback-event'; N = 'a resize refused on the stack''s own rollback event, with no _FAILED event, which was never met'; State = 'ready'
  Aws = { & $updateExisting (New-RsDeploy $seeEvents) (New-RsUpdateRollbackEvents $hostRefusal) }
  Calls = $updateCalls; Shape = $shapeNothing; Reason = $hostRefusal
  CallTag = '(plant sr8-update-removed)'
  OutTag = '(plants sr3-event-unread, sr6-rollback-event-unread)'
  LogTag = '(plants sr3-event-unread, sr6-rollback-event-unread, sr9-any-failure-refused, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr6-rollback-event-unread)'
}
Test-RsRefused @{
  Key = 'G-update-print'; N = 'a resize refused in what the deploy prints, with no event of this try'; State = 'ready'
  Aws = { & $updateExisting (New-RsDeploy $permissionWords) (New-RsEvents -Reason 'Made up: an older failure.' -Begin 'UPDATE_IN_PROGRESS' -Old) }
  Calls = $updateCalls; Shape = $shapeNothing; Reason = $permissionWords
  CallTag = '(plant sr8-update-removed)'
  OutTag = '(plants sr2-print-unread)'
  LogTag = '(plants sr2-print-unread, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr2-print-unread)'
}
Test-RsRefused @{
  Key = 'G-rollback-failed'; N = 'a refused resize whose rollback failed too'; State = 'ready'
  Aws = { & $updateExisting (New-RsDeploy $seeEvents) (New-RsEvents -Reason $permissionEvent -Begin 'UPDATE_IN_PROGRESS' -RollbackFailed) }
  Calls = $updateCalls; Shape = $shapeNothing; Reason = $permissionEvent
  CallTag = '(plant sr8-update-removed)'
  OutTag = '(plants sr3-event-unread)'
  LogTag = '(plants sr3-event-unread, sr9-any-failure-refused, sr18-no-refused-line)'
  NoteTag = '(plants sr1-cause-stays-deploy, sr3-event-unread, sr17-rollback-failed-is-deploy)'
}

# ==== H: no capacity, and then the removal refused ======================================================
# The message is that of a refused stack, or of the role when the role could not be taken, as for every other run whose
# cause is stack-refused.
$shapeFullRefused = 'run begun,deploy aws,deploy full,deploy unremoved,deploy refused,deploy failed'
Test-RsRefused @{
  Key = 'H-delete-refused'; N = 'a creation that met no capacity, whose delete-stack AWS then refuses'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsEvents -Reason $capEvent) -Delete (New-HpStep '' $deletedText 254) }
  Calls = $head + @($callById, $callList, $callDelete); Shape = $shapeFullRefused; Reason = $capEvent
  Unremoved = (Get-RsDeniedText 'DeleteStack' $stack); CallsSay = 'one try, the one delete-stack of its ID, no wait and no next zone'
  CallTag = '(no plant: the calls of a removal that AWS refuses are as they were)'
  OutTag = '(no plant: no plant changes this message, since sr16 changes the cause of the note alone)'
  LogTag = '(plants sr9-any-failure-refused, sr18-no-refused-line)'
  NoteTag = '(plant sr16-refused-removal-is-deploy)'
}
Test-RsRefused @{
  Key = 'H-wait-refused'; N = 'a creation that met no capacity, whose wait for the delete AWS then refuses'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsEvents -Reason $capEvent) -Wait (New-HpStep '' (Get-RsDeniedText 'DescribeStacks' (Get-RsStackId 1)) 255) }
  Calls = $head + $removal; Shape = $shapeFullRefused; Reason = $capEvent
  Unremoved = (Get-RsDeniedText 'DescribeStacks' $stack); CallsSay = 'one try, the delete and the wait of its ID, and no next zone'
  CallTag = '(no plant: the calls of a removal that AWS refuses are as they were)'
  OutTag = '(no plant: no plant changes this message, since sr16 changes the cause of the note alone)'
  LogTag = '(plants sr9-any-failure-refused, sr18-no-refused-line)'
  NoteTag = '(plant sr16-refused-removal-is-deploy)'
}

Test-RsRefused @{
  Key = 'H-delete-role'; N = 'a creation that met no capacity, whose delete-stack cannot be made for want of the role'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsEvents -Reason $capEvent) -Delete (New-HpStep '' "$roleText`n" 255) }
  Calls = $head + @($callById, $callList, $callDelete); Shape = $shapeFullRefused; Reason = $capEvent; Message = $roleMessage
  Unremoved = $roleText; CallsSay = 'one try, the one delete-stack of its ID, no wait and no next zone'
  CallTag = '(no plant: the calls of a removal that AWS refuses are as they were)'
  OutTag = '(plants sr4-role-unread, sr9-any-failure-refused, sr15-role-told-as-refusal)'
  LogTag = '(plants sr4-role-unread, sr9-any-failure-refused, sr15-role-told-as-refusal, sr18-no-refused-line)'
  NoteTag = '(plants sr4-role-unread, sr16-refused-removal-is-deploy)'
}

# ==== I: what is no refusal =============================================================================
# $C: Key, N, Aws (a scriptblock), NoNetwork, State ('ready' for an update), Shape, Message, Sentence and Tag.
function Test-RsNot($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): ${sec}: $($C.N)" -Body {
    param($h, $s)
    if ($C.ContainsKey('State')) { Initialize-Rs $h -State $C.State -Size 'l' -NoNetwork }
    elseif ($C.ContainsKey('NoNetwork')) { Initialize-Rs $h -NoNetwork }
    else { Initialize-Rs $h }
    Set-RsScenario $h $s (& $C.Aws)
    $got = Invoke-RsRun $h $s
    $message = if ($C.ContainsKey('Message')) { $C.Message } else { $deployFailed }
    $sentence = if ($C.ContainsKey('Sentence')) { $C.Sentence } else { $deploySentence }
    $p = New-HpProblems
    Add-HpRunProblems $p $got.Run 1
    Add-RsLastLineProblem $p $got.Run $message
    Add-RsShapeProblem $p $got.Log $C.Shape
    Add-RsNoteProblem $p $h $sentence $got.From $got.To
    Add-RsLeaseKeptProblem $p $h $got.Leases
    if (@($got.Calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation delete-stack' }).Count -ne $(if ($C.Shape.Contains('deploy removed')) { 1 } else { 0 })) { $p.Add("The delete-stack calls are not those of the log's lines; the calls: $(Get-RsNames $got.Calls)") }
    Write-HpProblems "$($C.Key): ${sec}: $($C.N): the message it had, the log's lines $($C.Shape) with no deploy refused line, the note '$sentence' and the lease pending $($C.Tag)" $p
  }
}
$anyTag = '(plant sr9-any-failure-refused)'
Test-RsNot @{
  Key = 'I-vcpu'; N = 'the account''s vCPU limit, in the stack''s events'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsEvents -Reason "$vcpuText $requestId") }
  Shape = 'run begun,deploy aws,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-capacity'; N = 'no capacity, with the one place to try'; NoNetwork = $true
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsEvents -Reason $capEvent) }
  Shape = 'run begun,deploy aws,deploy full,deploy removed,deploy failed'
  Message = "AWS has no $typeM host free in the host's zone; no stack was left."
  Sentence = "This host's setup failed: no-capacity $typeM."; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-rollback-other'; N = 'a rollback event with a made-up text that is no refusal, and no _FAILED event'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents 'Made up: the stack could not be made. Rollback requested by user.') }
  Shape = 'run begun,deploy failed'; Tag = '(plants sr9-any-failure-refused, sr19-any-rollback-reason-taken)'
}
Test-RsNot @{
  Key = 'I-rollback-capacity'; N = 'no capacity said on the rollback event alone, which is made up and is no refusal'; NoNetwork = $true
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsHostEvents "$capEvent Rollback requested by user.") }
  Shape = 'run begun,deploy failed'; Tag = '(plants sr9-any-failure-refused, sr19-any-rollback-reason-taken)'
}
Test-RsNot @{
  Key = 'I-update-rollback-other'; N = 'an update whose rollback event holds a text that is no refusal, and no _FAILED event'; State = 'ready'
  Aws = { & $updateExisting (New-RsDeploy $seeEvents) (New-RsUpdateRollbackEvents 'Made up: the stack could not be updated. Rollback requested by user.') }
  Shape = 'run begun,deploy failed'; Tag = '(plants sr9-any-failure-refused, sr19-any-rollback-reason-taken)'
}
Test-RsNot @{
  Key = 'I-failed-first'; N = 'a _FAILED event''s reason is taken before the rollback event''s, though only the latter is a refusal'
  Aws = {
    Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsStackEvents -Rows @(
        @('own', 'CREATE_IN_PROGRESS', 'User Initiated'), @('AWS::EC2::Instance', 'CREATE_FAILED', 'Made up: the instance was not made.'),
        @('own', 'ROLLBACK_IN_PROGRESS', $hostRefusal), @('own', 'ROLLBACK_COMPLETE', '')))
  }
  Shape = 'run begun,deploy aws,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-nested'; N = 'a nested stack''s rollback event with a refusal''s text is not the stack''s own'
  Aws = {
    Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsStackEvents -Rows @(
        @('own', 'CREATE_IN_PROGRESS', 'User Initiated'), @('nested', 'ROLLBACK_IN_PROGRESS', $hostRefusal), @('own', 'ROLLBACK_COMPLETE', '')))
  }
  Shape = 'run begun,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-template'; N = 'a template error, printed by the deploy'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy 'An error occurred (ValidationError) when calling the CreateChangeSet operation: Template format error: Unresolved resource dependencies [MadeUp] in the Resources block of the template') -Events (New-RsNoEvents) }
  Shape = 'run begun,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-cancelled'; N = 'a stack that failed, whose event says only that a creation was cancelled'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsEvents -Reason 'Resource creation cancelled') }
  Shape = 'run begun,deploy aws,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-capabilities'; N = 'capabilities that were not given'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy 'Requires capabilities : [CAPABILITY_NAMED_IAM]') -Events (New-RsNoEvents) }
  Shape = 'run begun,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-empty'; N = 'a failed deploy that prints nothing'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy '') -Events (New-RsNoEvents) }
  Shape = 'run begun,deploy failed'; Tag = $anyTag
}
Test-RsNot @{
  Key = 'I-before-deploy'; N = 'an AccessDenied of the existence check, which is no call of the deploy'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy $seeEvents) -Events (New-RsNoEvents) -Exist (New-HpStep '' (Get-RsDeniedText 'DescribeStacks' $stack) 254) }
  Shape = 'run begun,deploy failed'; Message = (Get-RsDeniedText 'DescribeStacks' $stack)
  Tag = '(no plant: no plant changes a call before the deploy)'
}
Test-RsNot @{
  Key = 'I-sign-in'; N = 'an expired sign-in at the deploy'
  Aws = { Get-RsCreation -Deploy (New-RsDeploy 'Unable to locate credentials. You can configure credentials by running "aws login".') -Events (New-RsNoEvents) }
  Shape = 'run begun,deploy failed'; Message = ($script:HpSignIn -replace '^agentspace: ', '')
  Tag = '(no plant: an expired sign-in is no failed call whose text a run looks at)'
}

# ==== J: a person's deploy ==============================================================================
# $C: Key, N, Text (what the deploy prints), PrintedOnce and Tag. The host is ready and its stack is there.
function Test-RsPerson($C) {
  if (-not (Get-Selected $C.Key)) { return }
  Invoke-HpInHome -Name "$($C.Key): operator.md#deploy: $($C.N)" -Body {
    param($h, $s)
    Initialize-Rs $h -State 'ready' -NoNetwork
    Set-RsScenario $h $s (& $updateExisting (New-RsDeploy $C.Text) (New-RsEvents -Reason $permissionEvent -Begin 'UPDATE_IN_PROGRESS'))
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('deploy', '-Host', 'agentspace') -Timeout 180
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-RsLastLineProblem $p $r $deployFailed
    if ($C.ContainsKey('PrintedOnce')) { Add-RsPrintedOnceProblem $p $r $C.Text }
    if (@($calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation deploy' }).Count -ne 1) { $p.Add("There is not exactly one cloudformation deploy; the calls: $(Get-RsNames $calls)") }
    if (@($calls | Where-Object { (Get-HpCallName $_) -cin 'aws cloudformation describe-stack-events', 'aws cloudformation delete-stack', 'aws cloudformation wait' }).Count -gt 0) { $p.Add("A person's deploy read the events or removed a stack; the calls: $(Get-RsNames $calls)") }
    Write-HpProblems "$($C.Key): operator.md#deploy: $($C.N): exit 1 with that message last, and no read of the stack's events $($C.Tag)" $p
  }
}
Test-RsPerson @{
  Key = 'J-person-role'; N = 'a person''s deploy when the role cannot be taken keeps its message, and the call''s text is on stderr once'
  Text = $roleText; PrintedOnce = $true
  Tag = '(no plant: no plant changes what a person''s deploy says)'
}
Test-RsPerson @{
  Key = 'J-person-aws'; N = 'a person''s deploy that AWS refuses in its own words keeps its message'
  Text = 'An error occurred (AccessDenied) when calling the CreateChangeSet operation: conformance-marker-denied'
  Tag = '(no plant: no plant changes what a person''s deploy says)'
}

Exit-ConformanceRun
