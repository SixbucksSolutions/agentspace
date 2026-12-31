#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `provision` when a step fails (docs/operator.md, "provision",
# "deploy", "AWS failures", "The operator's folder, one per command", "Which checks show it"), run
# through the test seam. Card #0156 (E0.07-T04-S02). The successful runs are in
# test-unmet-host-provision.ps1.
#
# EXPECTED TO FAIL AGAINST v0.06's OPERATOR, which has no `provision`: every case reports a FAIL there.
# A v0.07 build MUST pass every result line.
#
# What it does: each case makes its own throwaway home, seeds a registry (no record, a `creating`
# record or a `ready` one), one `pending` lease of the project, and the stand-ins of
# conformance/operator/host-provision-common.ps1, and makes one step fail. It then checks, for the
# step's failure: the calls made and none after it, the exit code, the step's own failure message as
# stderr's last line, the log's lines (`<step> failed reason=<message>` with the stand-in program's
# own error text where the step ran an AWS call, and no `run done` and no `place` line), the record
# (`failed` with last_attempt_at kept and an instance ID kept when the run learned one, for a host that
# was never `ready`; unchanged since step 3 for a `ready` host, which stays `ready`), provision.lock
# released, the lease left `pending` and its file as it was, and the operator's folder removed after
# the failure too.
#
#   - Each of steps 4 to 7 failing: deploy, start and the host's set-up, for a host that was never ready,
#     and the deploy and the set-up for a ready one; an expired sign-in with #0034's message. From #0647 steps
#     6 and 7 of a linux host are one set-up over two connections: the host's `failed` line at its unpack, install,
#     patch or bootstrap step, each with the message, the record, and the note's cause (`sync`, or `bootstrap` at
#     the bootstrap).
#   - A set-up's connections (#0647): one that ends with neither `finished` nor `failed` is made again, whether its
#     exit code is 255 or 0 or the host says `lost`. After one that gave a line of the script's, the new one is made at
#     once, with no call of AWS's between; after one that gave none, the host is started and waited for first. The
#     lines of a run read before are logged once; a restarted host's new run number is read from its first line; the
#     run gives up after 4 lost connections that had begun or that the host said were lost; other connections that
#     never began do not count; a line that is not known, or has no prefix, is passed over, and only `finished` sets a
#     host up.
#   - A localswim connection that fails, or is lost each time (with `go` and C:\Projects\localswim: SKIPPED without).
#   - A failed deploy for a ready host whose record held an instance_type: step 4.2 removed it before the first
#     call to AWS, and the failed deploy leaves the record without one (provision, step 4.2; pin P26).
#   - The existence check's StackStatus for provision: ROLLBACK_COMPLETE, a status ending
#     _IN_PROGRESS and any other status, each failing with operator.md's message before any
#     `cloudformation deploy`, recording `failed` for a host that was never ready and leaving a ready
#     host ready, the message in the log.
#   - A stack in REVIEW_IN_PROGRESS, which takes the create path: the existence check, then
#     cloudformation deploy with the creation parameters (the deploy then fails, so the run ends there).
#   - The 24-hour sweep: provision, as it makes its own operator\<hex>\ folder, removes a 32-hex folder
#     created more than 24 hours ago and leaves a younger one and a folder of another name, with the
#     folders' creation times set by the case.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, stand-ins for
# `aws`, `ssh`, `scp` and `go`, made-up instance IDs. A failure reason never quotes the program's output.
#
# The cases that lose a connection take the program's own 5 seconds after each loss: the file takes about 5 to 8
# minutes on a Windows host. The home of such a case holds a made-up localswim receipt, so that the token push is made
# and its place among the calls is seen.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-provision-failures.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$stack = 'agentspace-host-agentspace'
$leaseId = '11111111-1111-4111-8111-111111111111'
$oldTime = '2026-01-01T00:00:00Z'
$ec2Error = 'An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: You are not authorized to perform this operation.'
$deployFailed = 'Stack deploy failed; see the stack events in the console.'
$signInReason = $script:HpSignIn.Substring('agentspace: '.Length)
# A stack that does not exist is created: the existence check, the read of the linux/arm64 image's public parameter
# (dev lead, 2026-11-28, for v1.0-T00, pin L2), the deploy and the read of the stack. One that exists is updated, with
# no read of the image, and with the instance that the host's record names read once before the deploy (D252 A6).
# Either deploy, once it has succeeded, is followed by the call that names the host in the EC2 console
# (E1.15-T02-S14, #0585).
$stackNew = @('aws cloudformation describe-stacks', 'aws ssm get-parameter', 'aws cloudformation describe-stacks', 'aws cloudformation deploy', 'aws cloudformation describe-stacks', 'aws ec2 create-tags')
$stackOld = @('aws cloudformation describe-stacks', $script:HpLookCall, 'aws cloudformation deploy', 'aws cloudformation describe-stacks', 'aws ec2 create-tags')
$dsc = 'aws ec2 describe-instances'
# The one read a provisioning run makes after its cloudformation deploy failed with AWS's refusal (D193 X6). The
# stand-in answers it with nothing unless a case answers it, so no `deploy aws` line is written here; the line is
# test-unmet-host-provision-size.ps1's.
$dse = 'aws cloudformation describe-stack-events'
$vcpuStart = 'An error occurred (VcpuLimitExceeded) when calling the StartInstances operation: You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. Please visit http://aws.amazon.com/contact-us/ec2-request to request an adjustment to this limit.'
# A linux host's set-up that is not rejoined: one connection, its archive on its input, after step 5's start and wait,
# which asks for no patch check of a host launched long ago.
$setupOne = @($dsc, $dsc, 'ssh:setup')
# The note a set-up that failed at step $Step leaves: `bootstrap` at the bootstrap, `sync` at every other step.
function Add-NoteProblems($H, [string]$Word, $P) {
  $f = Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused'
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { $P.Add('The host''s folder holds no run-refused note'); return }
  $text = [IO.File]::ReadAllText($f)
  if ($text -cnotmatch "\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ This host's setup failed: $Word\.`n\z") { $P.Add("The note is not 'This host's setup failed: $Word.'") }
}

# One case: $C holds N (the name), Seed (none, creating or ready), Aws (overrides of the AWS answers),
# Rules (ssh and scp rules), Seq (the calls, in order), Shape (the log's lines), Msg (the step's failure
# message without its prefix), Id (the instance ID the final record holds, or empty) and Has (a line
# of stderr that the stand-in program wrote, which MUST pass through) and, optionally, Extra (a
# scriptblock taking the calls, the home and the problems list, which adds its own problems to the
# calls result), Tag (the plants of the calls result) and MsgTag (the plants of the message's and the
# log's results).
function Test-FailedStep($C) {
  Invoke-HpInHome -Name "${sec}: $($C.N)" -Body {
    param($h, $s)
    $ready = $C.Seed -in 'ready', 'ready-typed'
    $record = switch ($C.Seed) {
      'ready' { New-HpRecord 'agentspace' 'ready' $script:HpHostId $oldTime -NoInstanceType }
      'ready-typed' { New-HpRecord 'agentspace' 'ready' $script:HpHostId $oldTime }
      'creating' { New-HpRecord 'agentspace' 'creating' '' $oldTime }
      default { $null }
    }
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record | Where-Object { $_ }))
    Set-HpLeases $h @((New-HpLeaseRecord -Id $leaseId))
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $aws = if ($ready) { Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists } else { Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId }
    foreach ($k in $C.Aws.Keys) { $aws[$k] = $C.Aws[$k] }
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @($C.Rules) }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr
    $first = if ($calls.Count -gt 0) { Get-HpRecordFromText (Get-HpSnapshotText $s $calls[0]['n']) 'agentspace' } else { $null }

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $want = "agentspace: $($C.Msg)"
    if ($lines.Count -eq 0 -or $lines[-1] -cne $want) { $p.Add('The last line of stderr is not the step''s own failure message') }
    if ($C.Has -and -not ($lines -ccontains $C.Has)) { $p.Add('The AWS CLI''s own stderr line did not pass through') }
    Write-HpProblems "${sec}: $($C.N): exit 1 with the step's own failure message as its last line$($C.MsgTag)" $p

    $got = Get-HpSequence $calls
    $p = New-HpProblems
    if (($got -join ',') -cne ($C.Seq -join ',')) { $p.Add("The calls are not the steps up to the failure and nothing after it ($($got.Count) calls, not $($C.Seq.Count))") }
    # A creation's read of agentspace-shared, exactly; a run that creates no stack makes none (#0646).
    foreach ($m in (Get-HpSharedReadProblems $calls $(if ($C.Seq -ccontains 'aws ssm get-parameter') { 'Create' } else { 'None' }))) { $p.Add($m) }
    if ($C.Extra) { & $C.Extra $calls $h $p }
    Write-HpProblems "${sec}: $($C.N): the calls stop at the failed step, nothing after it runs$($C.Tag)" $p

    $p = New-HpProblems
    if ((Get-HpLogShape $log) -cne $C.Shape) { $p.Add("The log's lines are not: $($C.Shape) (they are: $(Get-HpLogShape $log))") }
    else {
      $lastLine = $log.Lines[$log.Lines.Count - 1]
      # Step 4's line alone carries type=<type>, the value the run passed as -InstanceType: the lease is a pending m, so
      # c9g.xlarge, the C type from v1.16 (D217 M1; operator.md, The provisioning run's log, `type`; provision step 4.3;
      # pin P24).
      $wantType = if ($lastLine.Step -ceq 'deploy') { ' type=c9g.xlarge' } else { '' }
      $wantReason = $wantType + ' reason=' + (($C.Msg -replace '[\x00-\x1f\x7f]', '?'))
      if ($lastLine.Rest -cne $wantReason) { $p.Add('The failed line''s reason is not the failure message without its agentspace: prefix, in full') }
      if (-not (Test-HpTimeBetween $lastLine.Time $t0 $t1)) { $p.Add('The failed line''s time is not the time it was written') }
    }
    if (@($log.Lines | Where-Object { $_.Step -eq 'place' -or ($_.Step -eq 'run' -and $_.Outcome -eq 'done') }).Count -gt 0) { $p.Add('The log holds a place line or run done after a failed step') }
    Write-HpProblems "${sec}: $($C.N): the log gets <step> failed with the whole failure message as its reason, and neither a place line nor run done (When step 4, 5, 6 or 7 fails; its log)$($C.MsgTag)" $p

    $p = New-HpProblems
    $fin = Get-HpRecord $h 'agentspace'
    if ($null -eq $first) { $p.Add('No record at the first call') }
    elseif ($null -eq $fin) { $p.Add('The record is gone') }
    else {
      $wantState = if ($ready) { 'ready' } else { 'failed' }
      if ($fin['state'] -cne $wantState) { $p.Add("The record's state is '$($fin['state'])', not $wantState") }
      if ($C.Id) { if ($fin['instance_id'] -cne $C.Id) { $p.Add('The record does not hold the instance ID the run learned') } }
      elseif ($fin.ContainsKey('instance_id')) { $p.Add('The record holds an instance ID the run never learned') }
      if ($fin['last_attempt_at'] -cne $first['last_attempt_at']) { $p.Add('last_attempt_at is not the run''s start, as step 3 wrote it') }
      if (-not (Test-HpTimeBetween $fin['last_attempt_at'] $t0 $t1)) { $p.Add('last_attempt_at is not the time of this run''s start') }
      # Only a successful machine read gives the record a type, even if the subsequent start fails.
      $wantType = $C.Shape -like '*deploy done*' -and -not $C.NoMachine
      if ($wantType -and $fin['instance_type'] -cne 'm9g.xlarge') { $p.Add('The record does not hold the instance_type read from EC2') }
      if (-not $wantType -and $fin.ContainsKey('instance_type')) { $p.Add('The record holds an instance_type without a machine read') }
      if (@($fin.Keys | Where-Object { $_ -notin 'project', 'stack', 'state', 'instance_id', 'instance_type', 'last_attempt_at' }).Count -gt 0) { $p.Add('The record holds another member') }
    }
    $box = Get-HpRecord $h 'swimcoach'
    if ($null -eq $box -or $box['instance_id'] -cne $script:HpBoxId -or $box['state'] -cne 'ready') { $p.Add('swimcoach''s record changed') }
    Write-HpProblems "${sec}: $($C.N): $(if ($ready) { 'a ready host is not written at all after step 3, and stays ready' } else { 'a host that was never ready is recorded failed, with last_attempt_at kept and the instance ID if the run learned one' }) (When step 4, 5, 6 or 7 fails)" $p

    $p = New-HpProblems
    if ($null -eq $log.Bytes) { $p.Add('The run never started: there is no provision.log') }
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held after the run ended') }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $h)) $leasesBefore)) { $p.Add('The lease state file changed: the lease was not left pending, as it was') }
    $dc = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation deploy' }) | Select-Object -First 1
    if ($dc) {
      $tpl = @($dc['paths'] | Where-Object { $_['arg'] -cmatch '\\agentspace\.yaml$' })
      if ($tpl.Count -ne 1 -or $tpl[0]['type'] -ne 'file' -or $null -eq (Get-HpOperatorHex $h $tpl[0]['arg'])) { $p.Add('The deploy did not see its template as a file under operator\<hex>\, so the folder removal after the failure shows nothing') }
    }
    if (@(Get-HpOperatorFolders $h).Count -ne 0) { $p.Add('A folder under operator\ was left after the failed run') }
    Write-HpProblems "${sec}: $($C.N): provision.lock released, the project's lease left pending and the file untouched, and the operator's own folder removed after the failure too (D48; The operator's folder, one per command)" $p
  }
}

# ---- Each of steps 4 to 7 failing, for a host that was never ready --------------------------------------
Test-FailedStep @{
  N = 'a failed deploy, for a host that was never ready'; Seed = 'none'
  Aws = @{ 'cloudformation deploy' = @((New-HpStep '' "A line the AWS CLI wrote to stderr`n" 255)) }
  Rules = @(); Seq = @('aws cloudformation describe-stacks', 'aws ssm get-parameter', 'aws cloudformation describe-stacks', 'aws cloudformation deploy', $dse); Shape = 'run begun,deploy failed'
  Msg = $deployFailed; Id = ''; Has = 'A line the AWS CLI wrote to stderr'
}
Test-FailedStep @{
  N = 'a failed start, whose AWS error text is the log line''s reason'; Seed = 'none'
  Aws = @{ 'ec2 describe-instances' = @((New-HpStep '' $ec2Error 254)) }
  Rules = @(); Seq = $stackNew + @($dsc); Shape = 'run begun,deploy done,start failed'
  Msg = $ec2Error; Id = $script:HpHostId; NoMachine = $true
}
$patchWhy = 'this boot''s patch run did not finish within 30 minutes; see journalctl -u agentspace-patch'
$unpackWhy = 'the SHA-256 of bootstrap.sh is not the one in the manifest'
Test-FailedStep @{
  N = 'a set-up whose install fails'; Seed = 'creating'
  Aws = @{}; Rules = @(@{ kind = 'ssh'; class = 'setup'; lines = @(Get-HpSetupLines -FailAt 'install'); err = "install wrote this`n" })
  Seq = $stackNew + $setupOne; Shape = 'run begun,deploy done,start done,setup begun,setup failed'
  Msg = (Get-HpSetupFailedReason 'install' 'it ended with exit code 100'); Id = $script:HpHostId; Has = 'install wrote this'
  Extra = { param($calls, $h, $p) Add-NoteProblems $h 'sync' $p }
}
Test-FailedStep @{
  N = 'a set-up whose patch step runs out, with the host''s own words'; Seed = 'none'
  Aws = @{}; Rules = @(@{ kind = 'ssh'; class = 'setup'; lines = @(Get-HpSetupLines -FailAt 'patch' -Why $patchWhy) })
  Seq = $stackNew + $setupOne; Shape = 'run begun,deploy done,start done,setup begun,setup part name=install,setup failed'
  Msg = (Get-HpSetupFailedReason 'patch' $patchWhy); Id = $script:HpHostId
  Extra = { param($calls, $h, $p) Add-NoteProblems $h 'sync' $p }
}
Test-FailedStep @{
  N = 'a set-up whose bootstrap fails'; Seed = 'none'
  Aws = @{}; Rules = @(@{ kind = 'ssh'; class = 'setup'; lines = @(Get-HpSetupLines -FailAt 'bootstrap' -Why 'it ended with exit code 7') })
  Seq = $stackNew + $setupOne; Shape = 'run begun,deploy done,start done,setup begun,setup part name=install,setup part name=patch,setup failed'
  Msg = (Get-HpSetupFailedReason 'bootstrap' 'it ended with exit code 7'); Id = $script:HpHostId
  Tag = ' (plant tw20-bootstrap-cause)'
  Extra = { param($calls, $h, $p) Add-NoteProblems $h 'bootstrap' $p }
}
Test-FailedStep @{
  N = 'a set-up whose archive the host refuses at its unpack'; Seed = 'creating'
  Aws = @{}; Rules = @(@{ kind = 'ssh'; class = 'setup'; lines = @("failed unpack 0 $unpackWhy"); code = 1 })
  Seq = $stackNew + $setupOne; Shape = 'run begun,deploy done,start done,setup begun,setup failed'
  Msg = (Get-HpSetupFailedReason 'unpack' $unpackWhy); Id = $script:HpHostId
  MsgTag = ' (plant tw26-unpack-names-output)'
  Extra = { param($calls, $h, $p) Add-NoteProblems $h 'sync' $p }
}
Test-FailedStep @{
  N = 'an expired AWS sign-in, with #0034''s message'; Seed = 'none'
  Aws = @{ 'cloudformation describe-stacks' = @((New-HpStep '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255)) }
  Rules = @(); Seq = @('aws cloudformation describe-stacks'); Shape = 'run begun,deploy failed'
  Msg = $signInReason; Id = ''
}

# ---- A ready host: the failure is logged and the record stays ready ----------------------------------------
Test-FailedStep @{
  N = 'a failed deploy, for a ready host'; Seed = 'ready'
  Aws = @{ 'cloudformation deploy' = @((New-HpStep '' '' 255)) }
  Rules = @(); Seq = @('aws cloudformation describe-stacks', $script:HpLookCall, 'aws cloudformation deploy', $dse); Shape = 'run begun,deploy failed'
  Msg = $deployFailed; Id = $script:HpHostId
}
# A ready record that holds an instance_type: step 4.2 removes it before any call to AWS, and a deploy that then
# fails leaves the record without one (operator.md, provision, step 4.2 and When step 4, 5, 6 or 7 fails; pin P26).
Test-FailedStep @{
  N = 'a failed deploy, for a ready host whose record held an instance_type, which step 4.2 removed'; Seed = 'ready-typed'
  Aws = @{ 'cloudformation deploy' = @((New-HpStep '' '' 255)) }
  Rules = @(); Seq = @('aws cloudformation describe-stacks', $script:HpLookCall, 'aws cloudformation deploy', $dse); Shape = 'run begun,deploy failed'
  Msg = $deployFailed; Id = $script:HpHostId
  Extra = {
    param($calls, $h, $p)
    $at = if ($calls.Count -gt 0) { Get-HpRecordFromText (Get-HpSnapshotText $s $calls[0]['n']) 'agentspace' } else { $null }
    if ($null -eq $at) { $p.Add('No record at the first call'); return }
    if ($at.ContainsKey('instance_type')) { $p.Add('The record still held its instance_type at the first call to AWS: step 4.2 removes it before any') }
  }
}
Test-FailedStep @{
  N = 'a set-up whose bootstrap fails, for a ready host'; Seed = 'ready'
  Aws = @{}; Rules = @(@{ kind = 'ssh'; class = 'setup'; lines = @(Get-HpSetupLines -FailAt 'bootstrap') })
  Seq = $stackOld + $setupOne; Shape = 'run begun,deploy done,start done,setup begun,setup part name=install,setup part name=patch,setup failed'
  Msg = (Get-HpSetupFailedReason 'bootstrap' 'it ended with exit code 100'); Id = $script:HpHostId
  Tag = ' (plant tw20-bootstrap-cause)'
  Extra = { param($calls, $h, $p) Add-NoteProblems $h 'bootstrap' $p }
}

# ---- A deploy refused for an expired sign-in makes no read, and a start refused past the vCPU limit (D193 X6) -----
Test-FailedStep @{
  N = 'an expired sign-in at cloudformation deploy, after which the stack''s events are not read'; Seed = 'ready'
  Aws = @{ 'cloudformation deploy' = @((New-HpStep '' "Unable to locate credentials. You can configure credentials by running `"aws login`".`r`n" 255)) }
  Rules = @(); Seq = @('aws cloudformation describe-stacks', $script:HpLookCall, 'aws cloudformation deploy'); Shape = 'run begun,deploy failed'
  Msg = $signInReason; Id = $script:HpHostId
}
Test-FailedStep @{
  N = 'a start refused with VcpuLimitExceeded, whose AWS text is the log line''s reason'; Seed = 'ready'
  Aws = @{ 'ec2 describe-instances' = @((New-HpDescribe 'stopped')); 'ec2 start-instances' = @((New-HpStep '' $vcpuStart 254)) }
  Rules = @(); Seq = $stackOld + @($dsc, 'aws ec2 start-instances'); Shape = 'run begun,deploy done,start failed'
  Msg = $vcpuStart; Id = $script:HpHostId
}

# ---- The existence check's StackStatus, through provision -------------------------------------------------
# The stand-in omits the ID. No call MAY change such a stack (D257 F11).
$rollback = "Left stack '$stack' as it is: The stack's identity could not be read."
$inProgress = { param($st) "Stack '$stack' is ${st}; try again once that operation has finished." }
$otherStatus = "Stack '$stack' is DELETE_FAILED, which no update can start from. Look at its events; it can still hold the host's instance and disk, so do not delete it unless nothing on the host is to be kept."
$one = @('aws cloudformation describe-stacks')
Test-FailedStep @{
  N = 'a stack in ROLLBACK_COMPLETE, for a host that was never ready'; Seed = 'none'
  Aws = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'ROLLBACK_COMPLETE')) }
  Rules = @(); Seq = $one; Shape = 'run begun,deploy kept,deploy failed'; Msg = $rollback; Id = ''
}
Test-FailedStep @{
  N = 'a stack in ROLLBACK_COMPLETE, for a ready host'; Seed = 'ready'
  Aws = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'ROLLBACK_COMPLETE')) }
  Rules = @(); Seq = $one; Shape = 'run begun,deploy kept,deploy failed'; Msg = $rollback; Id = $script:HpHostId
}
Test-FailedStep @{
  N = 'a stack in CREATE_IN_PROGRESS, for a creating host'; Seed = 'creating'
  Aws = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'CREATE_IN_PROGRESS')) }
  Rules = @(); Seq = $one; Shape = 'run begun,deploy failed'; Msg = (& $inProgress 'CREATE_IN_PROGRESS'); Id = ''
}
Test-FailedStep @{
  N = 'a stack in UPDATE_IN_PROGRESS, for a ready host'; Seed = 'ready'
  Aws = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_IN_PROGRESS')) }
  Rules = @(); Seq = $one; Shape = 'run begun,deploy failed'; Msg = (& $inProgress 'UPDATE_IN_PROGRESS'); Id = $script:HpHostId
}
Test-FailedStep @{
  N = 'a stack in a status no update can start from (DELETE_FAILED), which names no delete command'; Seed = 'none'
  Aws = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'DELETE_FAILED')) }
  Rules = @(); Seq = $one; Shape = 'run begun,deploy failed'; Msg = $otherStatus; Id = ''
}

# ---- A stack in REVIEW_IN_PROGRESS takes the create path --------------------------------------------------
# A review whose resource list is empty is cleared by its ID before a fresh creation (D257 F11).
$reviewId = 'arn:aws:cloudformation:us-east-2:' + ('0' * 12) + ':stack/' + $stack + '/00000000-0000-0000-0000-000000000001'
$review = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Stacks = @(@{ StackId = $reviewId; StackName = $stack; StackStatus = 'REVIEW_IN_PROGRESS' }) })
Test-FailedStep @{
  N = 'an empty stack in REVIEW_IN_PROGRESS is removed before a deploy with the creation parameters'; Seed = 'none'
  Aws = @{
    'cloudformation describe-stacks' = @($review, $review, (New-HpNoStack $stack))
    'cloudformation list-stack-resources' = @((New-HpStep '{"StackResourceSummaries":[]}'))
    'cloudformation delete-stack' = @((New-HpStep ''))
    'cloudformation wait' = @((New-HpStep ''))
    'cloudformation deploy' = @((New-HpStep '' '' 255))
  }
  Rules = @(); Seq = @('aws cloudformation describe-stacks', 'aws cloudformation list-stack-resources', 'aws cloudformation describe-stacks',
    'aws cloudformation delete-stack', 'aws cloudformation wait', 'aws cloudformation describe-stacks', 'aws ssm get-parameter',
    'aws cloudformation describe-stacks', 'aws cloudformation deploy', $dse)
  Shape = 'run begun,deploy removed,deploy failed'; Msg = $deployFailed; Id = ''
  Extra = {
    param($calls, $h, $p)
    $d = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation deploy' }) | Select-Object -First 1
    if (-not $d) { $p.Add('No cloudformation deploy was made'); return }
    $a = @($d['a'])
    $i = [Array]::IndexOf($a, '--parameter-overrides')
    if ($i -lt 0) { $p.Add('The deploy of a stack in REVIEW_IN_PROGRESS passed no --parameter-overrides: it MUST take the creation parameters'); return }
    $caPub = [IO.File]::ReadAllText((Join-Path $h.UserProfile '.agentspace\ca\agentspace_ca.pub')).Trim()
    $caKey = ($caPub -split '\s+')[0..1] -join ' '
    $want = @("SshPublicKey=$($script:HpKeyLine)", 'SubnetId=SUBNET_VALUE', 'VpcId=VPC_VALUE', "HostName=$stack", "CaPublicKey=$caKey", "ImageId=$($script:HpImage)", 'InstanceType=c9g.xlarge')
    $got = @($a | Select-Object -Skip ($i + 1))
    if (($got -join [char]0) -cne ($want -join [char]0)) { $p.Add('The overrides are not the creation parameters: SshPublicKey, SubnetId, VpcId, HostName and CaPublicKey, then ImageId=<image>, then InstanceType=<type>, in that order, one argument each') }
  }
}

# ---- A set-up's connections (#0647; D244 B3, D245 P3) ------------------------------------------------------
# A lost connection is made again with the whole archive; only the host's `finished` says it is set up. After a
# connection that gave a line of the script's, the new one is made at once, with no call of AWS's between the two.
# After one that gave none, the host is started and waited for first, as step 5 does.
$lostWhy = { param($how, $step) "The connection $how, at the step '$step'; the run connects again." }
$atOnce = @('ssh:setup')
$waited = @($dsc, $dsc, 'ssh:setup')
$pastParts = { param([string[]]$Names) ($Names | ForEach-Object { "setup part name=$_" }) -join ',' }
# $C: N, Plant, Setup (the answers, one a connection, the last repeating), Seq (the calls after the stack's), Shape
# (the log's lines after `start done`), Exit, Lost (the reasons of the `setup lost` lines, in order), Failed (the
# message of a failed run without its prefix, or empty), Note (the note's cause, or empty).
function Test-Rejoin($C) {
  Invoke-HpInHome -Name "${sec}: $($C.N)" -Body {
    param($h, $s)
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $script:HpHostId $oldTime)))
    New-HpClaudeMd $h
    New-HpFakeLocalswim -H $h | Out-Null
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists); setup = @($C.Setup) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 400
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r $C.Exit
    $got = @(Get-HpSequence $calls)
    $want = $stackOld + @($C.Seq)
    if (($got -join ',') -cne ($want -join ',')) { $p.Add("The calls differ: $($got.Count) calls, not $($want.Count); after the stack's they are $(($got | Select-Object -Skip $stackOld.Count) -join ',')") }
    $conns = @(Get-HpSetupCalls $calls)
    if ($conns.Count -gt 1) {
      $first = Get-HpStdin $s $conns[0]['n']
      if (@($conns | Where-Object { -not (Test-HpSameBytes (Get-HpStdin $s $_['n']) $first) }).Count -gt 0) { $p.Add('A new connection was not given the whole archive again, byte for byte') }
      if (@($conns | Where-Object { $_['alias'] -cne $conns[0]['alias'] -or (($_['a'] -join ' ') -cne ($conns[0]['a'] -join ' ')) }).Count -gt 0) { $p.Add('A new connection is not the same ssh as the first') }
    }
    $shape = "run begun,deploy done,start done,$($C.Shape)"
    if ((Get-HpLogShape $log) -cne $shape) { $p.Add("The log's lines are not: $shape (they are: $(Get-HpLogShape $log))") }
    $gotLost = @($log.Lines | Where-Object { $_.Step -ceq 'setup' -and $_.Outcome -ceq 'lost' } | ForEach-Object { $_.Rest })
    $wantLost = @($C.Lost | ForEach-Object { " reason=$_" })
    if (($gotLost -join '|') -cne ($wantLost -join '|')) { $p.Add("The setup lost lines' reasons are not the wanted ones ($($gotLost.Count) lines, not $($wantLost.Count): $($gotLost -join ' |'))") }
    foreach ($reason in @($C.Lost | Select-Object -Unique)) { if (-not ($lines -ccontains $reason)) { $p.Add('A lost connection''s reason is not on stderr'); break } }
    $fin = Get-HpRecord $h 'agentspace'
    if ($C.Failed) {
      if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $($C.Failed)") { $p.Add('The last line of stderr is not the failure''s own message') }
      $last = @($log.Lines | Select-Object -Last 1)
      if ($last.Count -ne 1 -or $last[0].Rest -cne " reason=$($C.Failed)") { $p.Add('The last log line''s reason is not the failure without its prefix') }
      if ($fin.ContainsKey('full_run_at') -or $fin.ContainsKey('last_success_at')) { $p.Add('The record holds a success after a run that gave up') }
    }
    elseif ($null -eq $fin -or $fin['state'] -cne 'ready' -or -not $fin.ContainsKey('full_run_at')) { $p.Add('The record is not ready with a full_run_at') }
    if ($C.Note) { Add-NoteProblems $h $C.Note $p }
    Write-HpProblems "${sec}: $($C.N) (step 7; #0647; $(if ($C.Plant.Contains(',')) { 'plants' } else { 'plant' }) $($C.Plant))" $p
  }
}
$whole = "setup begun,$(& $pastParts @('install', 'patch', 'bootstrap', 'swap', 'rules')),setup done,record done,place done placed=0,run done"
$lostOnce = "setup begun,setup part name=install,setup lost,$(& $pastParts @('patch', 'bootstrap', 'swap', 'rules')),setup done,record done,place done placed=0,run done"
$w1 = 'A made-up warning, sent once by the host before its connection was lost.'
$withW1 = @(Get-HpSetupLines -Warn @{ install = @($w1) })
$cut = @(Get-HpSetupLines -Warn @{ install = @($w1) } -Upto 'patch')
$lostOnceW = "setup begun,setup warning,setup part name=install,setup lost,$(& $pastParts @('patch', 'bootstrap', 'swap', 'rules')),setup done,record done,place done placed=0,run done"
Test-Rejoin @{
  N = 'a connection that ends with 255 after the patch step began is made again at once, and each line of the run is logged once'; Plant = 'tw2-rejoin-logs-again, tw23-always-waits'
  Setup = @(@{ lines = $cut; code = 255 }, @{ lines = $withW1 }); Seq = @($dsc, $dsc, 'ssh:setup') + $atOnce + @('ssh:push'); Shape = $lostOnceW; Exit = 0
  Lost = @(& $lostWhy 'ended with exit code 255' 'patch'); Failed = ''; Note = ''
}
Test-Rejoin @{
  N = 'a connection that ends with 0 and no last line is lost, not done'; Plant = 'tw3-exit-zero-is-done, tw23-always-waits'
  Setup = @(@{ lines = @(Get-HpSetupLines -Upto 'patch'); code = 0 }, @{}); Seq = @($dsc, $dsc, 'ssh:setup') + $atOnce + @('ssh:push'); Shape = $lostOnce; Exit = 0
  Lost = @(& $lostWhy 'ended with exit code 0' 'patch'); Failed = ''; Note = ''
}
Test-Rejoin @{
  N = 'a run the host says is lost is connected to again'; Plant = 'tw4-lost-line-is-done, tw23-always-waits'
  Setup = @(@{ lines = @((Get-HpSetupLines -Upto 'patch') + 'lost') }, @{}); Seq = @($dsc, $dsc, 'ssh:setup') + $atOnce + @('ssh:push'); Shape = $lostOnce; Exit = 0
  Lost = @(& $lostWhy 'said that the set-up had stopped before its end' 'patch'); Failed = ''; Note = ''
}
Test-Rejoin @{
  N = 'a host restarted in the middle gives a new run number, whose lines are all read again'; Plant = 'tw5-new-run-passed-over, tw23-always-waits'
  Setup = @(@{ lines = @(Get-HpSetupLines -Run 1 -Upto 'patch'); code = 255 }, @{ lines = @(Get-HpSetupLines -Run 2) }); Seq = @($dsc, $dsc, 'ssh:setup') + $atOnce + @('ssh:push')
  Shape = "setup begun,setup part name=install,setup lost,$(& $pastParts @('install', 'patch', 'bootstrap', 'swap', 'rules')),setup done,record done,place done placed=0,run done"; Exit = 0
  Lost = @(& $lostWhy 'ended with exit code 255' 'patch'); Failed = ''; Note = ''
}
Test-Rejoin @{
  N = 'connections that said nothing do not count against the 4, and the host is started and waited for before each new one'; Plant = 'tw6-counts-unbegun, tw24-silent-at-once'
  Setup = @(@{ lines = @(); code = 255 }, @{ lines = @(); code = 255 }, @{ lines = @(); code = 255 }, @{ lines = @(); code = 255 }, @{ lines = @(); code = 255 }, @{})
  Seq = @($dsc, $dsc, 'ssh:setup') + $waited + $waited + $waited + $waited + $waited + @('ssh:push')
  Shape = "setup begun,setup lost,setup lost,setup lost,setup lost,setup lost,$(& $pastParts @('install', 'patch', 'bootstrap', 'swap', 'rules')),setup done,record done,place done placed=0,run done"; Exit = 0
  Lost = @(1..5 | ForEach-Object { & $lostWhy 'ended with exit code 255' 'connect' }); Failed = ''; Note = ''
}
$gaveUp = Get-HpSetupFailedReason 'bootstrap' 'its connection was lost 4 times, and the last one ended with exit code 255'
Test-Rejoin @{
  N = 'the run gives up after 4 lost connections that had begun, at the step it was in, its tokens pushed once, when the patch step was done'; Plant = 'tw7-gives-up-late, tw20-bootstrap-cause, tw22-push-at-the-end, tw23-always-waits'
  Setup = @(@{ lines = @(Get-HpSetupLines -Upto 'bootstrap'); code = 255 })
  Seq = @($dsc, $dsc, 'ssh:setup', 'ssh:push') + $atOnce + $atOnce + $atOnce
  Shape = "setup begun,$(& $pastParts @('install', 'patch')),setup lost,setup lost,setup lost,setup failed"; Exit = 1
  Lost = @(1..3 | ForEach-Object { & $lostWhy 'ended with exit code 255' 'bootstrap' }); Failed = $gaveUp; Note = 'bootstrap'
}
# The host's own `lost` counts against the 4 whether `begun` came before it or not. A fifth connection would be a
# healthy one, so that a run that does not count them ends with exit 0 and is seen at once.
$justLost = @{ lines = @('lost') }
$gaveUpUnbegun = Get-HpSetupFailedReason 'connect' 'its connection was lost 4 times, and the last one said that the set-up had stopped before its end'
Test-Rejoin @{
  N = 'a lost that the host says with no begun before it counts against the 4, and the failure at the step connect names no output file'; Plant = 'tw23-always-waits, tw25-unbegun-lost-passed, tw26-unpack-names-output'
  Setup = @($justLost, $justLost, $justLost, $justLost, @{})
  Seq = @($dsc, $dsc, 'ssh:setup') + $atOnce + $atOnce + $atOnce
  Shape = 'setup begun,setup lost,setup lost,setup lost,setup failed'; Exit = 1
  Lost = @(1..3 | ForEach-Object { & $lostWhy 'said that the set-up had stopped before its end' 'connect' }); Failed = $gaveUpUnbegun; Note = 'sync'
}
# A line that is not known is passed over, a line with no prefix is not the script's, and a failure is one whatever
# follows it.
$noise = @('begun 1', 'step install', 'mystery line', 'raw:finished 40', 'raw:agentspace-setup finished 40', 'done install 4', 'done install nonsense', 'step patch', 'done patch 1', 'step bootstrap', 'done bootstrap 22', 'step swap', 'done swap 1', 'step rules', 'done rules 0', 'finished 40')
Test-Rejoin @{
  N = 'a line that is not known and a line without the prefix are passed over, and the run ends at finished'; Plant = 'tw8-unprefixed-counts'
  Setup = @(@{ lines = $noise }); Seq = @($dsc, $dsc, 'ssh:setup', 'ssh:push'); Shape = $whole; Exit = 0
  Lost = @(); Failed = ''; Note = ''
}

# ---- The localswim CLI's own connection (#0647) ------------------------------------------------------------------
# It needs `go` and the checkout, so these report SKIPPED on a machine without C:\Projects\localswim.
function Test-Localswim($C) {
  Invoke-HpInHome -Name "${sec}: $($C.N)" -NeedsLocalswim -Body {
    param($h, $s)
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $script:HpHostId $oldTime)))
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists); localswim = @($C.Answers) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -WithGo -Timeout 300
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r $C.Exit
    $sent = @(Get-HpSetupCalls $calls 'localswim')
    if ($sent.Count -ne $C.Connections) { $p.Add("There were $($sent.Count) localswim connections, not $($C.Connections)") }
    $parts = @($log.Lines | Where-Object { $_.Step -ceq 'setup' -and $_.Outcome -ceq 'part' -and $_.Rest -cmatch '^ name=localswim seconds=\d+$' })
    if ($parts.Count -ne $C.Parts) { $p.Add("The log holds $($parts.Count) setup part name=localswim lines, not $($C.Parts)") }
    if ($C.Failed) {
      if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $($C.Failed)") { $p.Add('The last line of stderr is not the localswim failure''s message') }
      $last = @($log.Lines | Select-Object -Last 1)
      if ($last.Count -ne 1 -or $last[0].Step -cne 'setup' -or $last[0].Outcome -cne 'failed' -or $last[0].Rest -cne " reason=$($C.Failed)") { $p.Add('The last log line is not setup failed with the localswim failure as its reason') }
      $fin = Get-HpRecord $h 'agentspace'
      if ($fin.ContainsKey('full_run_at') -or $fin.ContainsKey('last_success_at')) { $p.Add('The record holds a success after a failed localswim install') }
      Add-NoteProblems $h 'sync' $p
    }
    elseif ((Get-HpLogShape $log) -cne "run begun,quick skipped,deploy done,start done,$whole") { $p.Add("The log's lines are not: run begun,quick skipped,deploy done,start done,$whole (they are: $(Get-HpLogShape $log))") }
    if ($C.AfterSetup) {
      # Made again once the set-up is finished, so its part comes after the last step of the host's.
      $names = @($log.Lines | Where-Object { $_.Step -ceq 'setup' -and $_.Outcome -ceq 'part' } | ForEach-Object { if ($_.Rest -cmatch '^ name=([a-z0-9-]+) ') { $Matches[1] } })
      if ([Array]::IndexOf($names, 'localswim') -lt [Array]::IndexOf($names, 'rules')) { $p.Add('The connection made again did not wait for the set-up to be finished') }
    }
    Write-HpProblems "${sec}: $($C.N) (step 7; #0647; $(if ($C.Plant.Contains(',')) { 'plants' } else { 'plant' }) $($C.Plant))" $p
  }
}
$installFailedLs = 'Installing the localswim CLI failed.'
Test-Localswim @{ N = 'a localswim connection that fails fails the run, and the note says sync'; Plant = 'tw9-localswim-ignored'; Answers = @(@{ code = 3 }); Connections = 1; Parts = 0; Exit = 1; Failed = $installFailedLs; AfterSetup = $false }
Test-Localswim @{ N = 'a localswim connection that is lost once is made again once the set-up is finished'; Plant = 'tw10-localswim-no-retry'; Answers = @(@{ code = 1 }, @{ code = 0 }); Connections = 2; Parts = 1; Exit = 0; Failed = ''; AfterSetup = $true }
Test-Localswim @{ N = 'a localswim connection that is lost each time is made 3 times again and then fails the run'; Plant = 'tw11-localswim-too-often'; Answers = @(@{ code = 255 }); Connections = 4; Parts = 0; Exit = 1; Failed = $installFailedLs; AfterSetup = $false }

# ---- The 24-hour sweep, by provision ------------------------------------------------------------------------
# A command that makes its operator\<hex>\ folder first removes every folder there whose name is 32
# lowercase hex digits and whose creation time is more than 24 hours before now (operator.md, "The
# operator's folder, one per command"). provision makes its folder for the deploy step's template, so the
# run ends at the deploy, which fails, and the check is on what the stand-in aws saw at that call and on
# what is left. The folders' creation times are set by this case.
Invoke-HpInHome -Name "operator.md#the-operators-folder-one-per-command: provision removes a 32-hex folder created more than 24 hours ago as it makes its own, and leaves a younger one, a folder of another name and a v0.06 operator's file" -Body {
  param($h, $s)
  Initialize-HpHome -H $h
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId
  $aws['cloudformation deploy'] = @((New-HpStep '' '' 255))
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @() }
  $opDir = Join-Path $h.UserProfile '.agentspace\operator'
  $hexOld = '0123456789abcdef0123456789abcdef'
  $hexYoung = 'fedcba9876543210fedcba9876543210'
  $upper = 'ABCDEF0123456789ABCDEF0123456789'
  $now = [DateTime]::UtcNow
  foreach ($spec in @(@($hexOld, $now.AddHours(-25)), @($hexYoung, $now.AddHours(-23)), @($upper, $now.AddHours(-48)), @('system', $now.AddHours(-72)))) {
    $dir = Join-Path $opDir $spec[0]
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $dir) | Out-Null
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $dir 'file.txt')), 'x')
    [IO.Directory]::SetCreationTimeUtc((Assert-ConformancePath -ConformanceHome $h -Path $dir), $spec[1])
  }
  $v06 = Join-Path $opDir 'agentspace.yaml'
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $v06), 'a v0.06 file')
  [IO.File]::SetCreationTimeUtc((Assert-ConformancePath -ConformanceHome $h -Path $v06), $now.AddHours(-72))

  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $deploy = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation deploy' }) | Select-Object -First 1
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  if (-not $deploy) { $p.Add('No cloudformation deploy was made, so the run never made its folder') }
  else {
    $seen = @($deploy['opdirs'].Keys)
    if ($seen -ccontains $hexOld) { $p.Add('A folder created 25 hours ago still existed when the run''s deploy was called: the sweep comes as the run makes its folder') }
    if ($seen -cnotcontains $hexYoung) { $p.Add('A folder created 23 hours ago was removed') }
    if (@($seen | Where-Object { $_ -cmatch '^[0-9a-f]{32}$' -and $_ -cne $hexYoung }).Count -ne 1) { $p.Add('The deploy did not see exactly one more 32-hex folder, the run''s own') }
  }
  $has = { param($n) Test-Path -LiteralPath (Join-Path $opDir $n) }
  if (& $has $hexOld) { $p.Add('A folder created 25 hours ago was not removed') }
  if (-not (& $has $hexYoung)) { $p.Add('A folder created 23 hours ago was removed by the end of the run') }
  foreach ($n in $upper, 'system', 'agentspace.yaml') {
    if (-not (& $has $n)) { $p.Add("'$n' was removed, though it is not a folder of 32 lowercase hex digits (anything else there is left)") }
  }
  if (@(Get-HpOperatorFolders $h).Count -ne 1) { $p.Add('The run''s own folder was left, or the younger folder was removed: one 32-hex folder MUST remain') }
  Write-HpProblems "operator.md#the-operators-folder-one-per-command: provision removes a 32-hex folder created more than 24 hours ago as it makes its own, and leaves a younger one, a folder of another name and a v0.06 operator's file" $p
}

Exit-ConformanceRun
