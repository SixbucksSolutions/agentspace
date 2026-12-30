#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of a stack in UPDATE_ROLLBACK_FAILED (E1.20-T01-S01, #0678; D252 A7; docs/operator.md, "A stack
# that is stuck"; docs/conformance.md, "E1.20-T01-S01's cases and plants"), run through the test seam: a provisioning
# run goes on with its rollback by one `cloudformation continue-update-rollback` and waits, and a person's `deploy`
# makes no such call. The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default
# from conformance/defaults.ps1.
#
# A build older than this story's fails every result but those that show behavior it already has: that a person's
# `deploy` changes nothing, and that an update whose rollback failed for another reason keeps the cause deploy. A build
# of the story MUST pass every result line.
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1, seeds the
# project `agentspace`'s host record and a lease, and runs `provision` or `deploy`. The stand-in `aws` answers each
# read of the stack from a list, the last one repeating, so that a case gives the statuses that the wait sees. The
# wait reads about every 10 seconds, so a case that waits takes about that long for each status.
#
# Cases (the keys are this file's own, and `-Case` matches them):
#   continued   The rollback goes on: one call with the stack's name alone in the host's region, a wait through
#               UPDATE_ROLLBACK_IN_PROGRESS and UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS, then the deploy and a
#               ready host and lease.
#   again       The rollback fails again: the cause stack-stuck in the note, the log's line and the message.
#   never-moved Every read says UPDATE_ROLLBACK_FAILED: it counts only after 60 seconds.
#   refused     AWS refuses the call for want of a right: stack-refused.
#   denied-event The rollback fails again, and the events say AWS refused: stack-refused.
#   no-capacity The rollback fails again, for want of a free host: no-capacity.
#   reads-fail  Four reads in a row fail and the wait goes on.
#   five-fail   Five reads in a row fail and end the wait.
#   later       The deploy after the rollback fails and the stack is UPDATE_ROLLBACK_FAILED again: one call still.
#   role        With the stacks profile, the call runs in a session of the role.
#   person      A person's `deploy` makes no such call, and says what goes on with it.
#   nocap-update, other-update  An update whose rollback failed too: no-capacity when both failed for want of a free
#               host, and deploy when neither did.
#
# Each result's name ends in `(plant <id>-<name>)`, naming the plant it MUST fail under, or in `(no plant: <why>)`.
#
# SAFETY. As host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`, `scp` and
# `go`, and every write under the throwaway home. Every ID is made up, built from parts so that no source line holds
# one whole. A failure reason never quotes the program's output, an ID or a value.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-stuck-stack.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#a-stack-that-is-stuck'
$stack = 'agentspace-host-agentspace'
$hostId = $script:HpHostId
$region = 'us-east-1'
$oldTime = '2026-01-01T00:00:00Z'
$type = 'c9g.xlarge'
$leaseId = '11111111-1111-4111-8111-111111111111'
$roleProfile = 'agentspace-stacks'
$roleArn = 'arn:aws:iam::' + ('0' * 12) + ':role/conformance/agentspace-stacks'
$stuckMessage = "agentspace: Stack '$stack' is stuck in UPDATE_ROLLBACK_FAILED, and AWS could not go on with its rollback. agentspace's keeper is needed: docs/operator.md, `"A stack that is stuck`"."
$refusedMessage = "agentspace: AWS refused stack '$stack'. Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'."
$firstReason = 'Made up: the first reason of this rollback.'
$requestId = '(Service: Ec2, Status Code: 500, Request ID: ' + ('0' * 8) + '-' + ('0' * 4) + '-' + ('0' * 4) + '-' + ('0' * 4) + '-' + ('0' * 12) + ')'
$fullReason = "We currently do not have sufficient $type capacity in the Availability Zone you requested (us-east-1b). Our system will be working on provisioning additional capacity. $requestId"
function Get-Selected([string]$Key) { $Key -like $Case }

# ---- The answers ----------------------------------------------------------------------------------------------------
function New-SsStack([string]$Status) { New-HpStack $stack $Status $hostId $type }
$script:SsDescribe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ InstanceId = $script:HpHostId; State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; InstanceType = 'c9g.xlarge'; Placement = @{ AvailabilityZone = 'us-east-1b' } }) }) })
function New-SsReadError([int]$N) { New-HpStep '' "Could not connect to the endpoint URL: made-up read $N" 255 }
# The stack's events, newest first. Each row is: whether it is the stack's own, its status, its reason and its minutes
# from now. The stack's ID is made up.
$script:SsStackId = 'arn:aws:cloudformation:us-east-1:' + ('0' * 12) + ':stack/' + $stack + '/' + ('0' * 8) + '-' + ('0' * 4) + '-' + ('0' * 4) + '-' + ('0' * 4) + '-' + ('0' * 12)
function New-SsEvents([object[]]$Rows) {
  $events = @(foreach ($r in $Rows) {
      $e = [ordered]@{
        StackId = $script:SsStackId; LogicalResourceId = $(if ($r[0]) { $stack } else { 'Instance' })
        PhysicalResourceId = $(if ($r[0]) { $script:SsStackId } else { 'made-up-instance' })
        ResourceType = $(if ($r[0]) { 'AWS::CloudFormation::Stack' } else { 'AWS::EC2::Instance' })
        ResourceStatus = $r[1]; Timestamp = [DateTime]::UtcNow.AddMinutes($r[3]).ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
      }
      if ($r[2]) { $e['ResourceStatusReason'] = $r[2] }
      $e
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ StackEvents = $events })
}
# The events of a rollback that went on and failed again. The oldest failure newer than the newest
# UPDATE_ROLLBACK_IN_PROGRESS is $Reason; the failure of the first try, hours old, is not this one's.
function New-SsStuckEvents([string]$Reason) {
  New-SsEvents @(
    @($true, 'UPDATE_ROLLBACK_FAILED', 'The following resource(s) failed to update: [Instance].', 12),
    @($false, 'UPDATE_FAILED', 'Made up: a later reason of this rollback.', 11),
    @($false, 'UPDATE_FAILED', $Reason, 11),
    @($true, 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].', 10),
    @($false, 'UPDATE_FAILED', 'Made up: an old reason.', -360),
    @($true, 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].', -361),
    @($true, 'UPDATE_IN_PROGRESS', 'User Initiated', -362))
}

# ---- The home and the run -------------------------------------------------------------------------------------------
# The host `agentspace`, ready, in $region, with a pending lease.
function Initialize-SsHome($H) {
  $record = '{"project":"agentspace","region":"' + $region + '","stack":"' + $stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"' + $type + '","last_attempt_at":"' + $oldTime + '"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  Set-HpLeases $H @((New-HpLeaseRecord -Id $leaseId))
}
# The scenario of a run whose stack reads are $Stacks, with $More over its answers.
function Set-SsScenario($H, $S, [object[]]$Stacks, [hashtable]$More = @{}, [hashtable]$Secrets = @{}) {
  $aws = @{
    'cloudformation describe-stacks'        = @($Stacks)
    'cloudformation continue-update-rollback' = @((New-HpStep ''))
    'cloudformation deploy'                 = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'                = @($script:SsDescribe)
  }
  foreach ($k in $More.Keys) { $aws[$k] = $More[$k] }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @(); secrets = $Secrets }
}
function Invoke-SsRun($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 180 }

# ---- What a run did -------------------------------------------------------------------------------------------------
# `<service> <operation>` and the other arguments, with `--region <r>` and `--output <f>` taken out.
function Get-SsText($Call) {
  if ($Call['kind'] -cne 'aws') { return [string]$Call['kind'] }
  $a = @($Call['a'])
  $out = [System.Collections.Generic.List[string]]::new()
  for ($i = 0; $i -lt $a.Count; $i++) {
    if ($a[$i] -cin '--region', '--output') { $i++; continue }
    $out.Add([string]$a[$i])
  }
  $out -join ' '
}
function Get-SsNames($Calls) { (@($Calls | ForEach-Object { (Get-HpCallName $_) -replace '^aws ', '' })) -join ', ' }
# The indexes, in order, of the calls of one name.
function Find-SsCalls($Calls, [string]$Name) { for ($i = 0; $i -lt $Calls.Count; $i++) { if ((Get-HpCallName $Calls[$i]) -ceq "aws $Name") { $i } } }
function Get-SsRegion($Call) {
  $a = @($Call['a'])
  $i = [Array]::IndexOf($a, '--region')
  if ($i -ge 0 -and $i + 1 -lt $a.Count) { return [string]$a[$i + 1] }
  ''
}
# No call holds --resources-to-skip, in any form.
function Add-SsNoSkipProblem($P, $Calls) {
  if (@($Calls | Where-Object { @($_['a'] | Where-Object { [string]$_ -clike '--resources-to-skip*' }).Count -gt 0 }).Count -gt 0) { $P.Add('A call holds --resources-to-skip') }
}
# Exactly one continue, with the stack's name and no other argument, in the host's region.
function Add-SsOneContinueProblem($P, $Calls) {
  $at = @(Find-SsCalls $Calls 'cloudformation continue-update-rollback')
  if ($at.Count -ne 1) { $P.Add("There were $($at.Count) continue-update-rollback calls, not 1"); return }
  if ((Get-SsText $Calls[$at[0]]) -cne "cloudformation continue-update-rollback --stack-name $stack") { $P.Add('The continue-update-rollback call has an argument beside the stack''s name, or another name') }
  if ((Get-SsRegion $Calls[$at[0]]) -cne $region) { $P.Add("The continue-update-rollback call does not name the host's region, $region") }
}
function Get-SsRawLines($Log, [string]$Pattern) { @($Log.Lines | Where-Object { $_.Raw -cmatch $Pattern }) }
function Get-SsNote($H) {
  $f = Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused'
  if (Test-Path -LiteralPath $f -PathType Leaf) { [IO.File]::ReadAllText($f) } else { '' }
}
# The note is one line: a time, a space and a sentence that $Pattern matches whole.
function Add-SsNoteProblem($P, $H, [string]$Pattern, [string]$Say) {
  if ((Get-SsNote $H) -cnotmatch ('\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + $Pattern + "`n\z")) { $P.Add("The run's note is not one line that says $Say") }
}
function Add-SsLastLineProblem($P, $Run, [string]$Line) {
  $lines = Get-HpLines $Run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne $Line) { $P.Add('The last line of stderr is not the message the design gives') }
}
# What a run that stopped at its stack leaves: exit 1, no deploy, the lease pending with no change, and the host still
# recorded ready.
function Add-SsStoppedProblems($P, $H, $Run, $Calls, $LeasesBefore) {
  Add-HpRunProblems $P $Run 1
  if (@(Find-SsCalls $Calls 'cloudformation deploy').Count -ne 0) { $P.Add('A cloudformation deploy was made') }
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $H)) $LeasesBefore)) { $P.Add('The lease state file changed') }
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready') { $P.Add('The host is not left ready') }
}
# The one `deploy stuck` line, with AWS's reason.
function Add-SsStuckLineProblem($P, $Log, [string]$Reason) {
  $lines = @(Get-SsRawLines $Log ' deploy stuck ')
  if ($lines.Count -ne 1 -or $lines[0].Raw -cnotmatch (' deploy stuck stack=' + [regex]::Escape($stack) + ' reason=' + [regex]::Escape($Reason) + '$')) { $P.Add("There is not one line deploy stuck stack=<stack> reason=<AWS's reason>") }
}

# A case in a home of its own.
function Invoke-SsCase([string]$Key, [string]$Name, [scriptblock]$Body) {
  if (-not (Get-Selected $Key)) { return }
  Invoke-HpInHome -Name "${Key}: ${sec}: $Name" -Body $Body
}

# ==== The rollback goes on ============================================================================================
Invoke-SsCase 'continued' 'the rollback goes on' {
  param($h, $s)
  Initialize-SsHome $h
  Set-SsScenario $h $s @(
    (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsStack 'UPDATE_ROLLBACK_IN_PROGRESS'),
    (New-SsStack 'UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS'), (New-SsStack 'UPDATE_ROLLBACK_COMPLETE'), (New-SsStack 'UPDATE_COMPLETE'))
  $r = Invoke-SsRun $h $s
  $calls = @(Get-HpCalls $s)
  $log = Read-HpLog $h 'agentspace'

  $p = New-HpProblems
  Add-SsOneContinueProblem $p $calls
  Add-SsNoSkipProblem $p $calls
  Write-HpProblems "continued: ${sec}: a run that finds UPDATE_ROLLBACK_FAILED makes one continue-update-rollback in the host's region, with the stack's name alone and no --resources-to-skip (plant sk2-resources-to-skip)" $p

  $p = New-HpProblems
  $cont = @(Find-SsCalls $calls 'cloudformation continue-update-rollback')
  $deploy = @(Find-SsCalls $calls 'cloudformation deploy')
  $reads = @(Find-SsCalls $calls 'cloudformation describe-stacks')
  if ($cont.Count -ne 1 -or $deploy.Count -ne 1) { $p.Add("There is not one continue and one deploy; the calls: $(Get-SsNames $calls)") }
  else {
    $waited = @($reads | Where-Object { $_ -gt $cont[0] -and $_ -lt $deploy[0] })
    # The stale read, the rollback, its clean-up and its end.
    if ($waited.Count -lt 4) { $p.Add("Only $($waited.Count) reads of the stack came between the continue and the deploy, so the run did not wait for UPDATE_ROLLBACK_COMPLETE; the calls: $(Get-SsNames $calls)") }
    else {
      for ($i = 1; $i -lt 4; $i++) {
        $gap = ([long]$calls[$waited[$i]]['t'] - [long]$calls[$waited[$i - 1]]['t']) / [TimeSpan]::TicksPerSecond
        if ($gap -lt 8) { $p.Add("Two reads of the wait are $([int]$gap) seconds apart, not about 10"); break }
      }
    }
  }
  Write-HpProblems "continued: ${sec}: it reads the stack about every 10 seconds and deploys only after UPDATE_ROLLBACK_COMPLETE, through a stale UPDATE_ROLLBACK_FAILED and the clean-up status (plant sk3-no-wait)" $p

  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  $went = @(Get-SsRawLines $log (' deploy continue stack=' + [regex]::Escape($stack) + '$'))
  $done = @(Get-SsRawLines $log (' deploy continued stack=' + [regex]::Escape($stack) + '$'))
  if ($went.Count -ne 1 -or $done.Count -ne 1) { $p.Add('The log does not hold one deploy continue and one deploy continued line') }
  if ($r.Stderr -cnotmatch [regex]::Escape("Going on with the rollback of stack '$stack'...")) { $p.Add('The run did not say that it goes on with the rollback') }
  $rec = Get-HpRecord $h 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add('The host is not recorded ready') }
  $lease = @(Read-HpLeases $h | Where-Object { $_['id'] -ceq $leaseId })
  if ($lease.Count -ne 1 -or $lease[0]['state'] -cne 'ready') { $p.Add('The lease is not ready') }
  if (Get-SsNote $h) { $p.Add('A run that ended well left a run-refused note') }
  Write-HpProblems "continued: ${sec}: the run says it goes on, logs deploy continue and deploy continued, and ends with a ready host and lease and no note (no plant: none made for these lines)" $p
}

# ==== The rollback fails again ========================================================================================
function Test-SsStopped {
  param($H, $S, [object[]]$Stacks, [hashtable]$More)
  Initialize-SsHome $H
  Set-SsScenario $H $S $Stacks $More
  $before = Get-HpFileBytes (Get-HpLeasesFile $H)
  $t0 = [DateTime]::UtcNow
  $r = Invoke-SsRun $H $S
  [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $S); Log = (Read-HpLog $H 'agentspace'); Before = $before; Seconds = ([DateTime]::UtcNow - $t0).TotalSeconds }
}
$rollingThenFailed = @((New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsStack 'UPDATE_ROLLBACK_IN_PROGRESS'), (New-SsStack 'UPDATE_ROLLBACK_FAILED'))

Invoke-SsCase 'again' 'the rollback fails again' {
  param($h, $s)
  $x = Test-SsStopped $h $s $rollingThenFailed @{ 'cloudformation describe-stack-events' = @((New-SsStuckEvents $firstReason)) }
  $p = New-HpProblems
  Add-SsStoppedProblems $p $h $x.Run $x.Calls $x.Before
  Add-SsOneContinueProblem $p $x.Calls
  Add-SsNoSkipProblem $p $x.Calls
  Write-HpProblems "again: ${sec}: a rollback that fails again ends the run with exit 1 after one continue, no deploy and no --resources-to-skip, the lease pending and the host ready (plants sk1-second-continue, sk2-resources-to-skip)" $p

  $p = New-HpProblems
  Add-SsNoteProblem $p $h "This host's setup failed: stack-stuck\." 'stack-stuck'
  Add-SsStuckLineProblem $p $x.Log $firstReason
  Add-SsLastLineProblem $p $x.Run $stuckMessage
  Write-HpProblems "again: ${sec}: the note says stack-stuck, the log holds deploy stuck with the oldest reason of this rollback, and the last line names agentspace's keeper and the page (plant sk14-newest-reason)" $p
}

Invoke-SsCase 'never-moved' 'a stack that every read calls UPDATE_ROLLBACK_FAILED' {
  param($h, $s)
  $x = Test-SsStopped $h $s @((New-SsStack 'UPDATE_ROLLBACK_FAILED')) @{ 'cloudformation describe-stack-events' = @((New-SsStuckEvents $firstReason)) }
  $p = New-HpProblems
  Add-SsStoppedProblems $p $h $x.Run $x.Calls $x.Before
  Add-SsOneContinueProblem $p $x.Calls
  $cont = @(Find-SsCalls $x.Calls 'cloudformation continue-update-rollback')
  $reads = @(Find-SsCalls $x.Calls 'cloudformation describe-stacks' | Where-Object { $cont.Count -eq 1 -and $_ -gt $cont[0] })
  if ($reads.Count -ge 1) {
    $lasted = ([long]$x.Calls[$reads[-1]]['t'] - [long]$x.Calls[$cont[0]]['t']) / [TimeSpan]::TicksPerSecond
    if ($lasted -lt 55) { $p.Add("The wait's last read came $([int]$lasted) seconds after the continue, so the status from before the call counted before 60 seconds") }
    if ($lasted -gt 90) { $p.Add("The wait's last read came $([int]$lasted) seconds after the continue") }
  } else { $p.Add('No read of the stack followed the continue') }
  Add-SsNoteProblem $p $h "This host's setup failed: stack-stuck\." 'stack-stuck'
  Write-HpProblems "never-moved: ${sec}: a status that is UPDATE_ROLLBACK_FAILED from before the call counts only after 60 seconds, and then the run ends stack-stuck (plant sk15-stale-counts)" $p
}

Invoke-SsCase 'refused' 'AWS refuses the call for want of a right' {
  param($h, $s)
  $denied = New-HpStep '' 'An error occurred (AccessDenied) when calling the ContinueUpdateRollback operation: User: made-up-user is not authorized to perform: cloudformation:ContinueUpdateRollback' 254
  $x = Test-SsStopped $h $s @((New-SsStack 'UPDATE_ROLLBACK_FAILED')) @{ 'cloudformation continue-update-rollback' = @($denied) }
  $p = New-HpProblems
  Add-SsStoppedProblems $p $h $x.Run $x.Calls $x.Before
  Add-SsOneContinueProblem $p $x.Calls
  Add-SsNoSkipProblem $p $x.Calls
  Add-SsNoteProblem $p $h "This host's setup failed: stack-refused\." 'stack-refused'
  Add-SsLastLineProblem $p $x.Run $refusedMessage
  Write-HpProblems "refused: ${sec}: a call that AWS refuses for want of a right ends the run stack-refused, with the refusal's message that names aws-roles -Check (no plant: the refusal's matcher is another story's, and its plants are there)" $p
}

Invoke-SsCase 'denied-event' 'the rollback fails again and the events say that AWS refused' {
  param($h, $s)
  $why = 'Resource handler returned message: "You are not authorized to perform this operation. UnauthorizedOperation"'
  $x = Test-SsStopped $h $s $rollingThenFailed @{ 'cloudformation describe-stack-events' = @((New-SsStuckEvents $why)) }
  $p = New-HpProblems
  Add-SsStoppedProblems $p $h $x.Run $x.Calls $x.Before
  Add-SsNoteProblem $p $h "This host's setup failed: stack-refused\." 'stack-refused'
  Add-SsLastLineProblem $p $x.Run $refusedMessage
  Write-HpProblems "denied-event: ${sec}: a rollback that fails again on a refusal told in the events ends stack-refused (no plant: the refusal's matcher is another story's)" $p
}

Invoke-SsCase 'no-capacity' 'the rollback fails again for want of a free host' {
  param($h, $s)
  $x = Test-SsStopped $h $s $rollingThenFailed @{ 'cloudformation describe-stack-events' = @((New-SsStuckEvents $fullReason)) }
  $p = New-HpProblems
  Add-SsStoppedProblems $p $h $x.Run $x.Calls $x.Before
  Add-SsOneContinueProblem $p $x.Calls
  Add-SsNoteProblem $p $h "This host's setup failed: no-capacity [a-z0-9]+\.[a-z0-9]+( [a-z0-9-]+)?\." 'no-capacity and the type'
  Write-HpProblems "no-capacity: ${sec}: a rollback that fails again because AWS has no host free ends no-capacity, which a later try can cure (plant sk16-continue-no-capacity)" $p
}

# ==== The reads of the wait ===========================================================================================
Invoke-SsCase 'reads-fail' 'four reads in a row fail' {
  param($h, $s)
  Initialize-SsHome $h
  Set-SsScenario $h $s @(
    (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsReadError 1), (New-SsReadError 2), (New-SsReadError 3), (New-SsReadError 4),
    (New-SsStack 'UPDATE_ROLLBACK_IN_PROGRESS'), (New-SsStack 'UPDATE_ROLLBACK_COMPLETE'), (New-SsStack 'UPDATE_COMPLETE'))
  $r = Invoke-SsRun $h $s
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-SsOneContinueProblem $p $calls
  if (@(Find-SsCalls $calls 'cloudformation deploy').Count -ne 1) { $p.Add('There is not one cloudformation deploy') }
  Write-HpProblems "reads-fail: ${sec}: a read that fails is tried again, four in a row, and the run goes on to its deploy (plant sk17-one-failed-read)" $p
}

Invoke-SsCase 'five-fail' 'five reads in a row fail' {
  param($h, $s)
  # A sixth read would find the rollback complete, so a wait that goes on past five is seen.
  $x = Test-SsStopped $h $s @(
    (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsReadError 1), (New-SsReadError 2), (New-SsReadError 3), (New-SsReadError 4),
    (New-SsReadError 5), (New-SsStack 'UPDATE_ROLLBACK_COMPLETE'), (New-SsStack 'UPDATE_COMPLETE')) @{}
  $p = New-HpProblems
  Add-SsStoppedProblems $p $h $x.Run $x.Calls $x.Before
  Add-SsOneContinueProblem $p $x.Calls
  Add-SsNoteProblem $p $h "This host's setup failed: deploy\." 'deploy'
  $why = 'Could not connect to the endpoint URL: made-up read 5'
  $unended = @(Get-SsRawLines $x.Log (' deploy unended stack=' + [regex]::Escape("$stack reason=$why") + '$'))
  if ($unended.Count -ne 1) { $p.Add("The log does not hold one deploy unended line with the last read's reason") }
  Add-SsLastLineProblem $p $x.Run "agentspace: Stack '$stack' was last read as UPDATE_ROLLBACK_FAILED, and how its rollback ends is not known: $why. The next run looks again."
  Write-HpProblems "five-fail: ${sec}: five reads in a row that fail end the wait as a failure, with no deploy, and the stack is not told as stuck, since AWS can be going on with it (plant sk31-unread-is-stuck)" $p
}

# ==== Once a run ======================================================================================================
Invoke-SsCase 'later' 'the deploy after the rollback fails and the stack is stuck again' {
  param($h, $s)
  Initialize-SsHome $h
  Set-SsScenario $h $s @(
    (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsStack 'UPDATE_ROLLBACK_IN_PROGRESS'), (New-SsStack 'UPDATE_ROLLBACK_COMPLETE'),
    (New-SsStack 'UPDATE_ROLLBACK_FAILED')) @{
    'cloudformation deploy'                = @((New-HpStep '' "A made-up refusal of this deploy.`n" 255))
    'cloudformation describe-stack-events' = @((New-SsStuckEvents $firstReason))
  }
  $r = Invoke-SsRun $h $s
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  Add-SsOneContinueProblem $p $calls
  Add-SsNoSkipProblem $p $calls
  if (@(Find-SsCalls $calls 'cloudformation deploy').Count -ne 1) { $p.Add('There is not one cloudformation deploy') }
  Write-HpProblems "later: ${sec}: a run whose deploy after the rollback fails, with the stack UPDATE_ROLLBACK_FAILED again, does not go on with it a second time (no plant: the second existence check of a run is a resize's alone, which this run is not)" $p
}

# ==== The role ========================================================================================================
Invoke-SsCase 'role' 'the call runs in a session of the role' {
  param($h, $s)
  Initialize-SsHome $h
  Write-HpFile -H $h -Path (Join-Path $h.UserProfile 'no-aws\config') -Text "[default]`nregion = us-east-2`n`n[profile $roleProfile]`nrole_arn = $roleArn`nsource_profile = conformance-marker-source`n"
  $secrets = @{ id1 = 'made-up-access-key-id-one'; key1 = 'made-up+secret/access=key-one'; token1 = 'made-up+session/token-one==' }
  $session = New-HpStep (ConvertTo-Json -Compress -Depth 4 -InputObject ([ordered]@{
        Credentials     = [ordered]@{ AccessKeyId = $secrets['id1']; SecretAccessKey = $secrets['key1']; SessionToken = $secrets['token1']; Expiration = '2099-01-01T00:00:00+00:00' }
        AssumedRoleUser = [ordered]@{ AssumedRoleId = 'made-up-role-id:agentspace'; Arn = 'arn:aws:sts::' + ('0' * 12) + ":assumed-role/$roleProfile/agentspace" }
      }))
  Set-SsScenario $h $s @(
    (New-SsStack 'UPDATE_ROLLBACK_FAILED'), (New-SsStack 'UPDATE_ROLLBACK_IN_PROGRESS'), (New-SsStack 'UPDATE_ROLLBACK_COMPLETE'), (New-SsStack 'UPDATE_COMPLETE')) @{
    'configure get'   = @((New-HpStep "$roleArn`r`n"))
    'sts assume-role' = @($session)
  } $secrets
  $r = Invoke-SsRun $h $s
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-SsOneContinueProblem $p $calls
  $cont = @(Find-SsCalls $calls 'cloudformation continue-update-rollback')
  if ($cont.Count -eq 1 -and $cont[0] -ge 2) {
    if ((@($calls[$cont[0] - 2]['a']) -join ' ') -cne "configure get role_arn --profile $roleProfile") { $p.Add("The second call before the continue is not 'configure get role_arn --profile $roleProfile'") }
    $take = Get-SsText $calls[$cont[0] - 1]
    if ($take -cne "sts assume-role --role-arn $roleArn --role-session-name agentspace --duration-seconds 3600" -or (Get-SsRegion $calls[$cont[0] - 1]) -cne $region) { $p.Add('The call right before the continue is not the sts assume-role of the role in the host''s region') }
    if ((@($calls[$cont[0]]['envSecrets'] | Sort-Object) -join ',') -cne 'id1,key1,token1') { $p.Add('The continue does not run with the session''s three values') }
  } else { $p.Add('The continue has no two calls before it') }
  foreach ($c in @($calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation describe-stacks' })) {
    if (@($c['envSecrets']).Count -gt 0) { $p.Add('A read of the stack runs with a session''s values'); break }
  }
  $text = $r.Stderr + $r.Stdout + $(if ($null -ne (Get-HpFileBytes (Get-HpLogFile $h 'agentspace'))) { [IO.File]::ReadAllText((Get-HpLogFile $h 'agentspace')) })
  if (@($secrets.Values | Where-Object { $text.Contains($_) }).Count -gt 0) { $p.Add('Output or the log holds a session''s value') }
  Write-HpProblems "role: ${sec}: with the stacks profile, continue-update-rollback runs in a session of agentspace-stacks taken right before it, in the host's region, which no read holds and no output shows (plant sk13-no-session)" $p
}

# ==== A person's deploy ===============================================================================================
Invoke-SsCase 'person' 'a person''s deploy' {
  param($h, $s)
  Initialize-SsHome $h
  Set-SsScenario $h $s @((New-SsStack 'UPDATE_ROLLBACK_FAILED'))
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('deploy', '-Host', 'agentspace') -Timeout 180
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  $names = Get-SsNames $calls
  if (@($calls | Where-Object { (Get-HpCallName $_) -cin 'aws cloudformation continue-update-rollback', 'aws cloudformation deploy', 'aws cloudformation delete-stack' -or $_['kind'] -cne 'aws' }).Count -gt 0) { $p.Add("A person's deploy made a call that changes something or reaches the host; the calls: $names") }
  Add-SsNoSkipProblem $p $calls
  Write-HpProblems "person: ${sec}: a person's deploy of such a stack makes no continue-update-rollback and changes nothing (plant sk12-person-continues)" $p

  $p = New-HpProblems
  Add-SsLastLineProblem $p $r "agentspace: Stack '$stack' is UPDATE_ROLLBACK_FAILED, which no update can start from. Look at its events; it can still hold the host's instance and disk, so do not delete it unless nothing on the host is to be kept. A lease on the host, or 'agentspace-operator provision -Host agentspace', goes on with it."
  if ($r.Stderr -cmatch 'delete-stack') { $p.Add('The message names delete-stack') }
  Write-HpProblems "person: ${sec}: its line keeps today's words, says that a lease or provision goes on with it, and names no delete-stack (plant sk29-person-old-line)" $p
}

# ==== An update whose rollback failed too =============================================================================
function Test-SsUpdate([string]$Key, [string]$Reason, [string]$Pattern, [string]$Says) {
  Invoke-SsCase $Key $Says {
    param($h, $s)
    Initialize-SsHome $h
    $events = New-SsEvents @(
      @($true, 'UPDATE_ROLLBACK_FAILED', 'The following resource(s) failed to update: [Instance].', 12),
      @($false, 'UPDATE_FAILED', $Reason, 11),
      @($true, 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].', 11),
      @($false, 'UPDATE_FAILED', $Reason, 10),
      @($true, 'UPDATE_IN_PROGRESS', 'User Initiated', 10))
    Set-SsScenario $h $s @((New-SsStack 'UPDATE_COMPLETE')) @{
      'cloudformation deploy'                = @((New-HpStep '' "A made-up refusal of this deploy.`n" 255))
      'cloudformation describe-stack-events' = @($events)
    }
    $r = Invoke-SsRun $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-SsNoteProblem $p $h $Pattern $Says
    if (@(Find-SsCalls $calls 'cloudformation continue-update-rollback').Count -ne 0) { $p.Add('The run made a continue-update-rollback in the run that the rollback failed in') }
    Write-HpProblems $script:SsUpdateName $p
  }
}
$script:SsUpdateName = "nocap-update: ${sec}: an update and its rollback that both failed because AWS had no host free end no-capacity, not deploy, with no continue in that run (plant sk18-rollback-stays-deploy)"
Test-SsUpdate 'nocap-update' $fullReason "This host's setup failed: no-capacity [a-z0-9]+\.[a-z0-9]+( [a-z0-9-]+)?\." 'no-capacity'
$script:SsUpdateName = "other-update: ${sec}: an update and a rollback that failed for another reason keep the cause deploy (no plant: it is what the build did before)"
Test-SsUpdate 'other-update' 'Made up: an instance that did not come up.' "This host's setup failed: deploy\." 'deploy'

Exit-ConformanceRun
