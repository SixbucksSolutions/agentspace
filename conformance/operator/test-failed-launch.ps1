#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the look at a host's machine while a provisioning run's `cloudformation deploy` waits (E1.20-T01-S01,
# #0678; D252 A6; docs/operator.md, "deploy"; docs/conformance.md, "E1.20-T01-S01's cases and plants"), run through the
# test seam: a machine that a failed launch stopped is started once in a run, and no other stopped machine is. The
# program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1.
#
# A build older than this story's fails every result that needs a look, since it makes none. A build of the story MUST
# pass every result line.
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1, seeds the
# project `agentspace`'s ready host and a lease, and runs `provision` in a job. The stand-in `aws` waits inside
# `cloudformation deploy` (or `continue-update-rollback`) at a hook while the case changes what the next reads of the
# instance and of the stack answer, and then lets the call end. The looks come about every 10 seconds, so a case takes
# 25 to 80 seconds. The stand-in waits at a hook for 120 seconds at most.
#
# Cases (the keys are this file's own, and `-Case` matches them):
#   once        A failed launch, with the code that a real machine gave, is started once, after two looks and a read of the stack.
#   second      A second failed launch starts nothing and is the run's cause, noted while the stack still waits.
#   second-full The same for want of a free host: no-capacity.
#   refused     A start that AWS refuses has used the one time.
#   person      A machine that a person stopped is not started.
#   codes       Nor is one stopped on a schedule, with no reason, or with a reason that is not on the list.
#   stale       A failed launch from before the deploy is not started.
#   one-look    A failed launch that one look alone saw is not started.
#   settled     Nor is one seen while the stack is not in an update or its rollback.
#   creation    A creation is not looked at.
#   continue    The one start of a run is one over the rollback it goes on with and the deploy after it.
#
# Each result's name ends in `(plant <id>-<name>)`, naming the plant it MUST fail under, or in `(no plant: <why>)`.
#
# SAFETY. As host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`, `scp` and
# `go`, and every write under the throwaway home. The case rewrites the stand-in's scenario.json in the home, through
# the harness's path check, and removes no file. It ends no process: a run that it started ends by itself, or by the
# harness's own time limit, which ends the run by its handle. Every ID is made up, built from parts so that no source
# line holds one whole. A failure reason never quotes the program's output, an ID or a value.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-failed-launch.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#deploy'
$stack = 'agentspace-host-agentspace'
$hostId = $script:HpHostId
$oldTime = '2026-01-01T00:00:00Z'
$type = 'c9g.xlarge'
$leaseId = '11111111-1111-4111-8111-111111111111'
# The launch of the baseline, and of the two starts after it.
$launchA = '2020-01-01T00:00:00+00:00'
$launchB = '2020-01-01T01:00:00+00:00'
$launchC = '2020-01-01T02:00:00+00:00'
$why = 'Made up: AWS could not start the machine.'
function Get-Selected([string]$Key) { $Key -like $Case }

# ---- The answers ----------------------------------------------------------------------------------------------------
function New-FlMachine([string]$State, [string]$Launch, [string]$Code = '') {
  $i = [ordered]@{ InstanceId = $hostId; State = @{ Name = $State }; LaunchTime = $Launch; InstanceType = $type; Placement = @{ AvailabilityZone = 'us-east-2a' } }
  if ($Code) { $i['StateReason'] = [ordered]@{ Code = $Code; Message = $why } }
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @($i) }) })
}
function New-FlStack([string]$Status) { New-HpStack $stack $Status $hostId $type }
# The events of a deploy that failed for a reason that is no capacity and no refusal.
function New-FlEvents {
  $id = 'arn:aws:cloudformation:us-east-2:' + ('0' * 12) + ':stack/' + $stack + '/' + ('0' * 8) + '-' + ('0' * 4) + '-' + ('0' * 4) + '-' + ('0' * 4) + '-' + ('0' * 12)
  $at = [DateTime]::UtcNow.AddMinutes(10).ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
  $rows = @(
    @($true, 'UPDATE_ROLLBACK_COMPLETE', ''), @($true, 'UPDATE_ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to update: [Instance].'),
    @($false, 'UPDATE_FAILED', 'Made up: the instance did not reach running.'), @($true, 'UPDATE_IN_PROGRESS', 'User Initiated'))
  $events = @(foreach ($r in $rows) {
      $e = [ordered]@{
        StackId = $id; LogicalResourceId = $(if ($r[0]) { $stack } else { 'Instance' }); PhysicalResourceId = $(if ($r[0]) { $id } else { 'made-up-instance' })
        ResourceType = $(if ($r[0]) { 'AWS::CloudFormation::Stack' } else { 'AWS::EC2::Instance' }); ResourceStatus = $r[1]; Timestamp = $at
      }
      if ($r[2]) { $e['ResourceStatusReason'] = $r[2] }
      $e
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ StackEvents = $events })
}

# ---- The home and the run -------------------------------------------------------------------------------------------
function Initialize-FlHome($H) {
  $record = '{"project":"agentspace","stack":"' + $stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"' + $type + '","last_attempt_at":"' + $oldTime + '"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  Set-HpLeases $H @((New-HpLeaseRecord -Id $leaseId))
}
# The scenario of a run whose deploy waits at the hook `deploy`: $Aws over the answers of a healthy update.
function Set-FlScenario($H, $S, [hashtable]$Aws = @{}) {
  $all = @{
    'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_COMPLETE'))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n" '' 0 'deploy'))
    'ec2 describe-instances'         = @((New-FlMachine 'running' $launchA))
    'ec2 start-instances'            = @((New-HpStep '{}'))
  }
  foreach ($k in $Aws.Keys) { $all[$k] = $Aws[$k] }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $all; rules = @() }
}
# Changes some answers of the running scenario. The file is written beside itself and moved over, so that a stand-in
# reads the old one or the new one. A move that another reader stops is tried again.
function Set-FlAnswers($H, $S, [hashtable]$Change) {
  $path = Join-Path $S.Dir 'scenario.json'
  $doc = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($path)) -AsHashtable -DateKind String -Depth 30
  foreach ($k in $Change.Keys) { $doc['aws'][$k] = @($Change[$k]) }
  $next = Join-Path $S.Dir 'scenario.next.json'
  Write-HpFile -H $H -Path $next -Text (ConvertTo-Json -InputObject $doc -Depth 12 -Compress)
  for ($try = 1; ; $try++) {
    try { [IO.File]::Move((Assert-ConformancePath -ConformanceHome $H -Path $next), (Assert-ConformancePath -ConformanceHome $H -Path $path), $true); return }
    catch { if ($try -ge 50) { throw }; Start-Sleep -Milliseconds 100 }
  }
}
# The calls so far, read while the stand-ins write. A last line with no end is not there yet.
function Get-FlCalls($S) {
  $log = Join-Path $S.Dir 'calls.jsonl'
  if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return @() }
  $stream = [IO.File]::Open($log, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
  try { $text = [IO.StreamReader]::new($stream).ReadToEnd() } finally { $stream.Dispose() }
  $lines = @($text -split "`n")
  @($lines[0..($lines.Count - 1)] | Select-Object -SkipLast 1 | Where-Object { $_.Trim() -ne '' } | ForEach-Object { ConvertFrom-Json -InputObject $_ -AsHashtable })
}
function Get-FlStarts($Calls) { @($Calls | Where-Object { (Get-HpCallName $_) -ceq 'aws ec2 start-instances' }) }
function Test-FlById($Call) { (Get-HpCallName $Call) -ceq 'aws ec2 describe-instances' -and @($Call['a']) -ccontains '--instance-ids' }
# The reads of the instance by its ID after the first deploy call: while the deploy waits, they are the looks.
function Get-FlLooks($Calls) {
  $seen = $false
  @(foreach ($c in $Calls) { if ((Get-HpCallName $c) -ceq 'aws cloudformation deploy') { $seen = $true } elseif ($seen -and (Test-FlById $c)) { $c } })
}
function Get-FlText($Call) {
  $a = @($Call['a'])
  $out = [System.Collections.Generic.List[string]]::new()
  for ($i = 0; $i -lt $a.Count; $i++) { if ($a[$i] -cin '--region', '--output') { $i++; continue }; $out.Add([string]$a[$i]) }
  $out -join ' '
}
function Get-FlLogText($H) { $f = Get-HpLogFile $H 'agentspace'; if (Test-Path -LiteralPath $f -PathType Leaf) { $s = [IO.File]::Open($f, 'Open', 'Read', 'ReadWrite'); try { [IO.StreamReader]::new($s).ReadToEnd() } finally { $s.Dispose() } } else { '' } }
function Get-FlLogCount($H, [string]$Pattern) { @((Get-FlLogText $H) -split "`n" | Where-Object { $_ -cmatch $Pattern }).Count }
function Get-FlNote($H) { $f = Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused'; if (Test-Path -LiteralPath $f -PathType Leaf) { [IO.File]::ReadAllText($f) } else { '' } }
# Waits until $Until is true, for $Seconds at most, or until the run's job has ended. Returns whether it is.
function Wait-FlUntil([scriptblock]$Until, $Job, [int]$Seconds) {
  $end = [DateTime]::UtcNow.AddSeconds($Seconds)
  while (-not (& $Until) -and [DateTime]::UtcNow -lt $end -and $Job.State -notin 'Completed', 'Failed', 'Stopped') { Start-Sleep -Milliseconds 250 }
  [bool](& $Until)
}
# Runs `provision`, waits for the hook, and calls $While with the job. Every hook is released and the job received,
# whatever $While does. Returns the run.
function Invoke-FlRun($H, $S, [string]$Hook, [scriptblock]$While) {
  $job = Start-HpOperatorJob -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 240
  try {
    if (-not (Wait-HpHook -S $S -Name $Hook -Job $job -Seconds 90)) { throw "the run never reached the hook $Hook" }
    & $While $job
  } finally {
    foreach ($name in 'continue', 'deploy') { Release-HpHook -H $H -S $S -Name $name }
    $script:FlResult = Wait-HpOperatorJob $job
  }
  $script:FlResult
}
function Add-FlNoStartProblem($P, $Calls) { if (@(Get-FlStarts $Calls).Count -ne 0) { $P.Add("The machine was started $(@(Get-FlStarts $Calls).Count) time(s), not none") } }
function Add-FlLooksProblem($P, $Calls, [int]$Least) { if (@(Get-FlLooks $Calls).Count -lt $Least) { $P.Add("Only $(@(Get-FlLooks $Calls).Count) look(s) were made while the deploy waited, not $Least or more, so nothing was shown") } }
# One start, of the record's instance, in the host's region, and nothing else.
function Add-FlOneStartProblem($P, $Calls) {
  $starts = @(Get-FlStarts $Calls)
  if ($starts.Count -ne 1) { $P.Add("The machine was started $($starts.Count) time(s), not once"); return }
  if ((Get-FlText $starts[0]) -cne "ec2 start-instances --instance-ids $hostId") { $P.Add('The start is not of the record''s instance alone') }
  if (@($starts[0]['a']) -cnotcontains 'us-east-2') { $P.Add('The start does not name the host''s region') }
}
function Add-FlReadyProblem($P, $H, $Run) {
  Add-HpRunProblems $P $Run 0
  $lease = @(Read-HpLeases $H | Where-Object { $_['id'] -ceq $leaseId })
  if ($lease.Count -ne 1 -or $lease[0]['state'] -cne 'ready') { $P.Add('The lease is not ready') }
  if (Get-FlNote $H) { $P.Add('A run that ended well left a run-refused note') }
}
function Add-FlNoteProblem($P, [string]$Text, [string]$Word, [string]$When) {
  if ($Text -cnotmatch ('\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + [regex]::Escape("This host's setup failed: $Word") + "[^`n]*\.`n\z")) { $P.Add("$When there is no note that says $Word") }
}
function Invoke-FlCase([string]$Key, [string]$Name, [scriptblock]$Body) {
  if (-not (Get-Selected $Key)) { return }
  Invoke-HpInHome -Name "${Key}: ${sec}: $Name" -Body $Body
}
# What the case's While sets so that a run goes on: the machine runs and the stack is complete.
function Set-FlHealthy($H, $S, [string]$Launch) {
  Set-FlAnswers $H $S @{ 'ec2 describe-instances' = @((New-FlMachine 'running' $Launch)); 'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_COMPLETE')) }
}

# ==== Once ============================================================================================================
Invoke-FlCase 'once' 'a machine that a failed launch stopped' {
  param($h, $s)
  Initialize-FlHome $h
  Set-FlScenario $h $s
  $seen = @{}
  $r = Invoke-FlRun $h $s 'deploy' {
    param($job)
    Set-FlAnswers $h $s @{ 'ec2 describe-instances' = @((New-FlMachine 'stopped' $launchB 'Client.InvalidKMSKey')); 'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_IN_PROGRESS')) }
    $seen['started'] = Wait-FlUntil { @(Get-FlStarts (Get-FlCalls $s)).Count -ge 1 } $job 50
    # Two more looks at the same launch, which was started from, so nothing more may come of it. A third is waited
    # for, so that the second has been acted on.
    $count = @(Get-FlLooks (Get-FlCalls $s)).Count
    $null = Wait-FlUntil { @(Get-FlLooks (Get-FlCalls $s)).Count -ge $count + 3 } $job 45
    $seen['calls'] = @(Get-FlCalls $s)
    Set-FlHealthy $h $s $launchB
  }
  $calls = @(Get-HpCalls $s)

  $p = New-HpProblems
  $deployAt = @(for ($i = 0; $i -lt $calls.Count; $i++) { if ((Get-HpCallName $calls[$i]) -ceq 'aws cloudformation deploy') { $i } })
  $before = @(for ($i = 0; $i -lt $calls.Count; $i++) { if ($deployAt.Count -and $i -lt $deployAt[0] -and (Test-FlById $calls[$i])) { $calls[$i] } })
  if ($before.Count -ne 1 -or (Get-FlText $before[0]) -cne "ec2 describe-instances --instance-ids $hostId") { $p.Add("Before the deploy there is not the one read of the instance by its ID, the baseline; there are $($before.Count)") }
  Add-FlOneStartProblem $p $calls
  Write-HpProblems "once: ${sec}: a run reads the instance once before its deploy, and starts it once when a failed launch stopped it, by its ID in the host's region (plant sk5-second-start)" $p

  $p = New-HpProblems
  $startAt = -1; for ($i = 0; $i -lt $calls.Count; $i++) { if ((Get-HpCallName $calls[$i]) -ceq 'aws ec2 start-instances') { $startAt = $i; break } }
  if ($startAt -lt 0) { $p.Add('No start was made') }
  else {
    $looks = @(Get-FlLooks @($calls[0..$startAt]))
    if ($looks.Count -lt 2) { $p.Add("The start came after $($looks.Count) look(s), not after two that saw the same failed launch") }
    if (@($calls[0..$startAt] | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation describe-stacks' -and $deployAt.Count -and [int]$_['n'] -gt [int]$calls[$deployAt[0]]['n'] }).Count -lt 1) { $p.Add('The stack was not read before the start') }
  }
  Write-HpProblems "once: ${sec}: it starts only after two looks in a row saw the failed launch and the stack was read (plant sk10-first-look-starts)" $p

  $p = New-HpProblems
  Add-FlReadyProblem $p $h $r
  if ((Get-FlLogCount $h (' deploy start-again reason=Client\.InvalidKMSKey: ' + [regex]::Escape($why) + '$')) -ne 1) { $p.Add('There is not one line deploy start-again reason=<code>: <message>') }
  if ((Get-FlLogCount $h ' deploy start-(failed|refused) ') -ne 0) { $p.Add('There is a start-failed or start-refused line') }
  if ($r.Stderr -cnotmatch [regex]::Escape('AWS could not start the machine (Client.InvalidKMSKey), so it is started once more')) { $p.Add('The run did not say that the machine is started once more') }
  Write-HpProblems "once: ${sec}: it logs deploy start-again, says that the machine is started once more, and ends with a ready lease and no note (plant sk30-real-code-unknown)" $p
}

# ==== A second failure ===============================================================================================
# The deploy fails in the end. The machine fails to start, is started once, and fails again with a new launch.
function Test-FlSecond {
  param($H, $S, [string]$Code, [string]$Status, [string]$StartAnswer = '')
  Initialize-FlHome $H
  $aws = @{ 'cloudformation deploy' = @((New-HpStep '' "A made-up refusal of this deploy.`n" 255 'deploy')); 'cloudformation describe-stack-events' = @((New-FlEvents)) }
  if ($StartAnswer) { $aws['ec2 start-instances'] = @((New-HpStep '' $StartAnswer 254)) }
  Set-FlScenario $H $S $aws
  $seen = @{ failedLine = $false; note = ''; before = (Get-HpFileBytes (Get-HpLeasesFile $H)) }
  $r = Invoke-FlRun $H $S 'deploy' {
    param($job)
    Set-FlAnswers $H $S @{ 'ec2 describe-instances' = @((New-FlMachine 'stopped' $launchB $Code)); 'cloudformation describe-stacks' = @((New-FlStack $Status)) }
    $null = Wait-FlUntil { @(Get-FlStarts (Get-FlCalls $S)).Count -ge 1 } $job 50
    Set-FlAnswers $H $S @{ 'ec2 describe-instances' = @((New-FlMachine 'stopped' $launchC $Code)) }
    if ($StartAnswer) {
      # Two looks at the new launch, and a third, so that the second has been acted on.
      $count = @(Get-FlLooks (Get-FlCalls $S)).Count
      $null = Wait-FlUntil { @(Get-FlLooks (Get-FlCalls $S)).Count -ge $count + 3 } $job 45
    } else {
      $seen['failedLine'] = Wait-FlUntil { (Get-FlLogCount $H ' deploy start-failed ') -ge 1 } $job 35
      $null = Wait-FlUntil { (Get-FlNote $H) -ne '' } $job 5
      $count = @(Get-FlLooks (Get-FlCalls $S)).Count
      $null = Wait-FlUntil { @(Get-FlLooks (Get-FlCalls $S)).Count -ge $count + 1 } $job 20
    }
    $seen['note'] = Get-FlNote $H
    $seen['looks'] = @(Get-FlLooks (Get-FlCalls $S)).Count
    Set-FlAnswers $H $S @{ 'ec2 describe-instances' = @((New-FlMachine 'running' $launchC)); 'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_ROLLBACK_COMPLETE')) }
  }
  $seen['run'] = $r
  $seen['calls'] = @(Get-HpCalls $S)
  $seen
}

Invoke-FlCase 'second' 'a machine that fails to start twice' {
  param($h, $s)
  $x = Test-FlSecond $h $s 'Server.InternalError' 'UPDATE_IN_PROGRESS'
  $p = New-HpProblems
  Add-FlOneStartProblem $p $x.calls
  if ($x.looks -lt 3) { $p.Add("Only $($x.looks) look(s) were made, so the second failure was not shown") }
  if ((Get-FlLogCount $h (' deploy start-failed reason=Server\.InternalError: ' + [regex]::Escape($why) + '$')) -ne 1) { $p.Add('There is not exactly one line deploy start-failed reason=<code>: <message>') }
  Write-HpProblems "second: ${sec}: a second failed launch starts nothing and is logged deploy start-failed, once (plant sk5-second-start)" $p

  $p = New-HpProblems
  Add-HpRunProblems $p $x.run 1
  Add-FlNoteProblem $p $x.note 'start-failed Server.InternalError' 'While the deploy still waited'
  Add-FlNoteProblem $p (Get-FlNote $h) 'start-failed Server.InternalError' 'At the run''s end'
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $h)) $x.before)) { $p.Add('The lease state file changed') }
  Write-HpProblems "second: ${sec}: the note says start-failed with the code at once, while the stack still waits, and still when the deploy has failed, and the lease stays pending (plant sk19-note-at-the-end-only)" $p
}

Invoke-FlCase 'second-full' 'a machine that AWS has no host free for, twice' {
  param($h, $s)
  $x = Test-FlSecond $h $s 'Server.InsufficientInstanceCapacity' 'UPDATE_ROLLBACK_IN_PROGRESS'
  $p = New-HpProblems
  Add-HpRunProblems $p $x.run 1
  Add-FlOneStartProblem $p $x.calls
  Add-FlNoteProblem $p $x.note 'no-capacity ' 'While the deploy still waited'
  Add-FlNoteProblem $p (Get-FlNote $h) 'no-capacity ' 'At the run''s end'
  Write-HpProblems "second-full: ${sec}: a second failed launch for want of a free host ends no-capacity, under a rollback too (plant sk20-capacity-says-start)" $p
}

Invoke-FlCase 'refused' 'a start that AWS refuses' {
  param($h, $s)
  $x = Test-FlSecond $h $s 'Server.InternalError' 'UPDATE_IN_PROGRESS' 'An error occurred (IncorrectInstanceState) when calling the StartInstances operation: The instance is not in a state from which it can be started.'
  $p = New-HpProblems
  Add-FlOneStartProblem $p $x.calls
  if ($x.looks -lt 3) { $p.Add("Only $($x.looks) look(s) were made, so the failed launch after the refusal was not shown") }
  if ((Get-FlLogCount $h ' deploy start-refused reason=.*IncorrectInstanceState') -ne 1) { $p.Add('There is not exactly one line deploy start-refused reason=<text>') }
  Write-HpProblems "refused: ${sec}: a start that AWS refuses is logged deploy start-refused and has used the one time: no other start follows (plant sk21-refused-start-again)" $p

  $p = New-HpProblems
  Add-HpRunProblems $p $x.run 1
  Add-FlNoteProblem $p $x.note 'start-failed Server.InternalError' 'While the deploy still waited'
  Add-FlNoteProblem $p (Get-FlNote $h) 'start-failed Server.InternalError' 'At the run''s end'
  Write-HpProblems "refused: ${sec}: the run notes start-failed with the code at once and ends with it (plant sk19-note-at-the-end-only)" $p
}

# ==== Machines that MUST NOT be started ===============================================================================
# A deploy that waits while the reads of the instance answer $Machines, the looks' own answers in their order, the last
# repeating, under the stack status $Status. It ends once $Looks looks were made.
function Test-FlLeft {
  param($H, $S, [object[]]$Machines, [string]$Status, [int]$Looks, [object]$Baseline = $null)
  Initialize-FlHome $H
  $aws = @{}
  if ($null -ne $Baseline) { $aws['ec2 describe-instances'] = @($Baseline) }
  Set-FlScenario $H $S $aws
  $seen = @{}
  $r = Invoke-FlRun $H $S 'deploy' {
    param($job)
    # The answers are by the number of reads before, so the looks' answers follow those already made.
    $made = @(Get-FlCalls $S | Where-Object { (Get-HpCallName $_) -ceq 'aws ec2 describe-instances' }).Count
    $first = if ($null -ne $Baseline) { $Baseline } else { New-FlMachine 'running' $launchA }
    $answers = @(for ($i = 0; $i -lt $made; $i++) { $first }) + @($Machines)
    Set-FlAnswers $H $S @{ 'ec2 describe-instances' = $answers; 'cloudformation describe-stacks' = @((New-FlStack $Status)) }
    $null = Wait-FlUntil { @(Get-FlLooks (Get-FlCalls $S)).Count -ge $Looks } $job (12 * $Looks + 15)
    $seen['calls'] = @(Get-FlCalls $S)
    Set-FlHealthy $H $S $launchB
  }
  $seen['run'] = $r
  $seen
}
function Add-FlLeftProblems($P, $H, $X, [int]$Looks) {
  Add-FlNoStartProblem $P $X.calls
  Add-FlLooksProblem $P $X.calls $Looks
  Add-FlReadyProblem $P $H $X.run
  if ((Get-FlLogCount $H ' deploy start-(again|failed|refused) ') -ne 0) { $P.Add('The log holds a line of a start') }
}

Invoke-FlCase 'person' 'a machine that a person stopped' {
  param($h, $s)
  $x = Test-FlLeft $h $s @((New-FlMachine 'stopped' $launchB 'Client.UserInitiatedShutdown')) 'UPDATE_IN_PROGRESS' 3
  $p = New-HpProblems
  Add-FlLeftProblems $p $h $x 3
  Write-HpProblems "person: ${sec}: a machine that a person stopped while the deploy waits is not started (plant sk4-stop-started)" $p
}

Invoke-FlCase 'codes' 'a machine stopped for a reason that is not on the list' {
  param($h, $s)
  $machines = @(foreach ($code in 'Server.ScheduledStop', '', 'Client.MadeUpCode') { New-FlMachine 'stopped' $launchB $code; New-FlMachine 'stopped' $launchB $code })
  $x = Test-FlLeft $h $s $machines 'UPDATE_IN_PROGRESS' 6
  $p = New-HpProblems
  Add-FlLeftProblems $p $h $x 6
  Write-HpProblems "codes: ${sec}: a machine stopped on a schedule, with no reason, or with a reason that is not on the list, is not started (plant sk4-stop-started)" $p
}

Invoke-FlCase 'stale' 'a failed launch from before the deploy' {
  param($h, $s)
  $old = New-FlMachine 'stopped' $launchA 'Server.InternalError'
  $x = Test-FlLeft $h $s @($old) 'UPDATE_IN_PROGRESS' 3 -Baseline $old
  $p = New-HpProblems
  Add-FlLeftProblems $p $h $x 3
  Write-HpProblems "stale: ${sec}: a failed launch whose launch time is the baseline's, so from before the deploy, is not started (plant sk6-stale-start)" $p
}

Invoke-FlCase 'one-look' 'a failed launch that one look alone saw' {
  param($h, $s)
  $machines = @((New-FlMachine 'stopped' $launchB 'Server.InternalError'), (New-FlMachine 'running' $launchB),
    (New-FlMachine 'stopped' $launchC 'Server.InternalError'), (New-FlMachine 'running' $launchC))
  $x = Test-FlLeft $h $s $machines 'UPDATE_IN_PROGRESS' 4
  $p = New-HpProblems
  Add-FlLeftProblems $p $h $x 4
  Write-HpProblems "one-look: ${sec}: a failed launch that one look alone saw, gone at the next, is not started (plant sk10-first-look-starts)" $p
}

Invoke-FlCase 'settled' 'a failed launch while the stack is not in an update or its rollback' {
  param($h, $s)
  $x = Test-FlLeft $h $s @((New-FlMachine 'stopped' $launchB 'Server.InternalError')) 'UPDATE_COMPLETE_CLEANUP_IN_PROGRESS' 3
  $p = New-HpProblems
  Add-FlLeftProblems $p $h $x 3
  Write-HpProblems "settled: ${sec}: a failed launch seen while the stack is in neither UPDATE_IN_PROGRESS nor UPDATE_ROLLBACK_IN_PROGRESS is not started (plant sk22-any-stack-status)" $p
}

# ==== A creation =====================================================================================================
Invoke-FlCase 'creation' 'a creation' {
  param($h, $s)
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'creating' '' $oldTime)))
  Set-HpLeases $h @((New-HpLeaseRecord -Id $leaseId))
  Set-FlScenario $h $s @{
    'cloudformation describe-stacks' = @((New-HpNoStack $stack), (New-FlStack 'CREATE_COMPLETE'))
    'ec2 describe-instances'         = @((New-FlMachine 'stopped' $launchB 'Server.InternalError'))
  }
  $seen = @{}
  $r = Invoke-FlRun $h $s 'deploy' {
    param($job)
    $null = Wait-FlUntil { $false } $job 25
    $seen['calls'] = @(Get-FlCalls $s)
    Set-FlAnswers $h $s @{ 'ec2 describe-instances' = @((New-FlMachine 'running' $launchB)) }
  }
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@($seen.calls | Where-Object { Test-FlById $_ }).Count -ne 0) { $p.Add('A creation read an instance by its ID while it waited, or before its deploy') }
  Add-FlNoStartProblem $p $seen.calls
  Write-HpProblems "creation: ${sec}: a creation is not looked at (no plant: a creation's record has no instance ID, so no plant of the look reaches it)" $p
}

# ==== One start in a run, over the rollback and the deploy after it =====================================================
Invoke-FlCase 'continue' 'a failed launch during the rollback, and another during the deploy after it' {
  param($h, $s)
  Initialize-FlHome $h
  Set-FlScenario $h $s @{
    'cloudformation describe-stacks'          = @((New-FlStack 'UPDATE_ROLLBACK_FAILED'))
    'cloudformation continue-update-rollback' = @((New-HpStep '' '' 0 'continue'))
  }
  $seen = @{ started = $false; deploy = $false }
  $r = Invoke-FlRun $h $s 'continue' {
    param($job)
    # The baseline was read before the call, so the machine's next answer is a failed launch.
    Set-FlAnswers $h $s @{ 'ec2 describe-instances' = @((New-FlMachine 'stopped' $launchB 'Server.InternalError')); 'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_ROLLBACK_IN_PROGRESS')) }
    Release-HpHook -H $h -S $s -Name 'continue'
    $seen['started'] = Wait-FlUntil { @(Get-FlStarts (Get-FlCalls $s)).Count -ge 1 } $job 50
    Set-FlAnswers $h $s @{ 'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_ROLLBACK_COMPLETE')) }
    $seen['deploy'] = Wait-HpHook -S $s -Name 'deploy' -Job $job -Seconds 30
    if ($seen['deploy']) {
      Set-FlAnswers $h $s @{ 'ec2 describe-instances' = @((New-FlMachine 'stopped' $launchC 'Server.InternalError')); 'cloudformation describe-stacks' = @((New-FlStack 'UPDATE_IN_PROGRESS')) }
      $count = @(Get-FlLooks (Get-FlCalls $s)).Count
      $null = Wait-FlUntil { @(Get-FlLooks (Get-FlCalls $s)).Count -ge $count + 3 } $job 45
    }
    Set-FlHealthy $h $s $launchC
  }
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  if (-not $seen.started) { $p.Add('No start was made while the rollback went on') }
  if (-not $seen.deploy) { $p.Add('The run never reached its deploy') }
  Add-FlOneStartProblem $p $calls
  if ((Get-FlLogCount $h ' deploy start-again ') -ne 1) { $p.Add('There is not one deploy start-again line') }
  if ((Get-FlLogCount $h ' deploy start-failed ') -ne 1) { $p.Add('The failed launch during the deploy is not logged as the second failure') }
  Add-FlReadyProblem $p $h $r
  Write-HpProblems "continue: ${sec}: the one start is made while the rollback goes on, the failed launch during the deploy after it starts nothing, and a deploy that ends well leaves no note (plant sk23-one-start-each)" $p
}

Exit-ConformanceRun
