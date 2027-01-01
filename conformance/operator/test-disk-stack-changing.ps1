#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check that no disk is changed beside a stack that changes or a machine that starts (E1.20-T01-S01, #0678;
# D252 A8; docs/operator.md, "disk", "grow" and "A lease's disks"; docs/conformance.md, "E1.20-T01-S01's cases and
# plants"), run through the test seam, on a linux/arm64 host. The program under test is the one AGENTSPACE_OPERATOR_CMD
# names; unset, it takes its default from conformance/defaults.ps1.
#
# A build older than this story's fails every result that expects a refusal. A build of the story MUST pass every
# result line.
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1, seeds the
# project `agentspace`'s ready host, and runs a command. For a refusal the stand-in `aws` answers each read from the
# scenario, and the case judges that no call changes anything: each `aws` call reads, and the host is asked for no step
# but a disk's check. For what goes on, the stand-in's `disks` key answers the disk calls from a file that they change.
#
# Cases (the keys are this file's own, and `-Case` matches them):
#   add, grow-disk, rename, remove, grow    Each command beside a stack in an `*_IN_PROGRESS` status, and beside a
#                                           machine that is `pending`.
#   read-fails   A read of the stack that fails refuses `-Add` and `grow`.
#   lock         `grow` beside a held provision.lock is refused.
#   goes-on      `-Add` under REVIEW_IN_PROGRESS and UPDATE_ROLLBACK_COMPLETE, `-Remove` with no stack, `grow` of a
#                stopped host whose stack does not change, and the list, which asks nothing of the stack.
#   run          A provisioning run's lease disk beside a stack that changes.
#
# Each result's name ends in `(plant <id>-<name>)`, naming the plant it MUST fail under, or in `(no plant: <why>)`.
#
# SAFETY. As host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`, `scp` and
# `go`, and every write under the throwaway home. The `lock` case opens the host's lock file in that home and closes it
# again. Every ID is made up, built from parts so that no source line holds one whole. A failure reason never quotes
# the program's output, an ID or a value.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-disk-stack-changing.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#disk'
$stack = 'agentspace-host-agentspace'
$hostId = $script:HpHostId
$oldTime = '2026-01-01T00:00:00Z'
$type = 'c9g.xlarge'
$zone = 'us-east-2a'
$disk = 'agentspace-git-repo'
$newDisk = 'agentspace-build-output'
$diskVolume = 'vol' + '-' + ('0d' * 8) + '1'
$rootVolume = 'vol' + '-' + ('0e' * 8) + '1'
$leaseId = '11111111-1111-4111-8111-111111111111'
$plainId = '22222222-2222-4222-8222-222222222222'
$startingMessage = "agentspace: Host 'agentspace' is starting, so no disk was changed; run the same command again once it runs."
function Get-Selected([string]$Key) { $Key -like $Case }
function Get-DgChangingMessage([string]$Status) { "agentspace: The stack of host 'agentspace' is changing ($Status), so no disk was changed; run the same command again once it has finished." }

# ---- The answers ----------------------------------------------------------------------------------------------------
function New-DgInstance([string]$State) {
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @([ordered]@{
              InstanceId = $hostId; State = @{ Name = $State }; LaunchTime = '2020-01-01T00:00:00+00:00'; InstanceType = $type; Placement = @{ AvailabilityZone = $zone }
              RootDeviceName = '/dev/sda1'; BlockDeviceMappings = @([ordered]@{ DeviceName = '/dev/sda1'; Ebs = @{ VolumeId = $rootVolume } }, [ordered]@{ DeviceName = '/dev/sdf'; Ebs = @{ VolumeId = $diskVolume } })
            }) }) })
}
# The disks of the host: the one named disk, attached.
$script:DgDisks = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Volumes = @([ordered]@{
          VolumeId = $diskVolume; Size = 64; VolumeType = 'gp3'; Iops = 3000; Throughput = 125; State = 'in-use'; AvailabilityZone = $zone
          Attachments = @(@{ VolumeId = $diskVolume; InstanceId = $hostId; State = 'attached' })
          Tags = @(@{ Key = 'agentspace-project'; Value = 'agentspace' }, @{ Key = 'agentspace-platform'; Value = 'linux/arm64' }, @{ Key = 'agentspace-name'; Value = $disk })
        }) })
$script:DgRoot = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Volumes = @(@{ VolumeId = $rootVolume; Size = 20; State = 'in-use' }) })

# ---- The home and the runs -------------------------------------------------------------------------------------------
function Initialize-DgHome($H) {
  $record = '{"project":"agentspace","stack":"' + $stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"' + $type + '","last_attempt_at":"' + $oldTime + '"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
}
function Set-DgScenario($H, $S, [object]$StackStep, [string]$State = 'running', [object]$Volumes = $script:DgDisks) {
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{
    aws = @{
      'cloudformation describe-stacks'    = @($StackStep)
      'ec2 describe-instances'            = @((New-DgInstance $State))
      'ec2 describe-snapshots'            = @((New-HpStep '{"Snapshots":[]}'))
      'ec2 describe-volumes'              = @($Volumes)
      'ec2 describe-volumes-modifications' = @((New-HpStep '{"VolumesModifications":[]}'))
    }
    rules = @()
  }
}
# The arguments of each command this file runs.
function Get-DgArguments([string]$Command) {
  $disks = @('disk', '-Host', 'agentspace', '-Platform', 'linux/arm64')
  switch ($Command) {
    'add' { $disks + @('-Add', $newDisk, '-GiB', '64') }
    'grow-disk' { $disks + @('-Grow', $disk, '-GiB', '100') }
    'rename' { $disks + @('-Rename', $disk, '-Name', 'agentspace-git-clone') }
    'remove' { $disks + @('-Remove', $disk, '-Confirm', "agentspace:$disk") }
    'list' { $disks }
    'grow' { @('grow', '-Host', 'agentspace') }
  }
}
function Invoke-DgRun($H, $S, [string]$Command) { Invoke-HpOperator -H $H -S $S -Arguments (Get-DgArguments $Command) -Timeout 60 }
# The calls that change something: an aws call that does not only read, and a step on the host but a disk's check.
function Get-DgChanges($Calls) {
  @($Calls | Where-Object {
      if ($_['kind'] -ceq 'aws') { $_['a'][0] -cnotin 'configure', 'sts' -and $_['a'][1] -cnotmatch '\A(describe|get|list)-' }
      elseif ($_['kind'] -ceq 'ssh') { [string]$_['disk'] -cnotlike 'check *' }
      else { $true }
    })
}
function Add-DgNoChangeProblem($P, $Calls) {
  $changes = @(Get-DgChanges $Calls)
  if ($changes.Count) { $P.Add("$($changes.Count) call(s) changed something or reached the host, the first $(Get-HpCallName $changes[0])") }
}
function Add-DgLastLineProblem($P, $Run, [string]$Line) {
  $lines = Get-HpLines $Run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne $Line) { $P.Add('The last line of stderr is not the message the design gives') }
}
function Invoke-DgCase([string]$Key, [string]$Name, [scriptblock]$Body) {
  if (-not (Get-Selected $Key)) { return }
  Invoke-HpInHome -Name "${Key}: ${sec}: $Name" -Body $Body
}

# ==== Each command, beside a stack that changes and beside a machine that starts ====================================
$commands = @(
  @{ Key = 'add'; Say = 'disk -Add'; Status = 'UPDATE_IN_PROGRESS'; Plant = 'plant sk7-disk-asks-nothing'; Pending = 'plant sk11-pending-passes' }
  @{ Key = 'grow-disk'; Say = 'disk -Grow'; Status = 'UPDATE_ROLLBACK_IN_PROGRESS'; Plant = 'plant sk7-disk-asks-nothing'; Pending = 'plant sk11-pending-passes' }
  @{ Key = 'rename'; Say = 'disk -Rename'; Status = 'UPDATE_COMPLETE_CLEANUP_IN_PROGRESS'; Plant = 'plants sk7-disk-asks-nothing, sk24-cleanup-passes'; Pending = 'plant sk11-pending-passes' }
  @{ Key = 'remove'; Say = 'disk -Remove'; Status = 'UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS'; Plant = 'plant sk24-cleanup-passes'; Pending = 'plant sk11-pending-passes' }
  @{ Key = 'grow'; Say = 'grow'; Status = 'UPDATE_IN_PROGRESS'; Plant = 'plant sk8-grow-asks-nothing'; Pending = 'plants sk8-grow-asks-nothing, sk11-pending-passes' }
)
foreach ($c in $commands) {
  $volumes = if ($c.Key -ceq 'grow') { $script:DgRoot } else { $script:DgDisks }
  $title = "$($c.Say) beside a stack in $($c.Status) exits 1 with the changing line, and makes no call that changes anything ($($c.Plant))"
  Invoke-DgCase $c.Key $title {
    param($h, $s)
    Initialize-DgHome $h
    Set-DgScenario $h $s (New-HpStack $stack $c.Status $hostId $type) 'running' $volumes
    $r = Invoke-DgRun $h $s $c.Key
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-DgLastLineProblem $p $r (Get-DgChangingMessage $c.Status)
    Add-DgNoChangeProblem $p $calls
    Write-HpProblems "$($c.Key): ${sec}: $title" $p
  }
  $title = "$($c.Say) beside a machine that is pending exits 1 with the starting line, and makes no call that changes anything ($($c.Pending))"
  Invoke-DgCase $c.Key $title {
    param($h, $s)
    Initialize-DgHome $h
    Set-DgScenario $h $s (New-HpStack $stack 'UPDATE_COMPLETE' $hostId $type) 'pending' $volumes
    $r = Invoke-DgRun $h $s $c.Key
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-DgLastLineProblem $p $r $startingMessage
    Add-DgNoChangeProblem $p $calls
    Write-HpProblems "$($c.Key): ${sec}: $title" $p
  }
}

# ==== A read of the stack that fails ==================================================================================
foreach ($what in 'add', 'grow') {
  $volumes = if ($what -ceq 'grow') { $script:DgRoot } else { $script:DgDisks }
  $title = "$what when the stack cannot be read exits 1, and makes no call that changes anything (plant sk25-unread-passes)"
  Invoke-DgCase "read-fails-$what" $title {
    param($h, $s)
    Initialize-DgHome $h
    Set-DgScenario $h $s (New-HpStep '' 'An error occurred (Throttling) when calling the DescribeStacks operation: Rate exceeded' 254) 'running' $volumes
    $r = Invoke-DgRun $h $s $what
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-DgNoChangeProblem $p $calls
    if (@($calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation describe-stacks' }).Count -eq 0) { $p.Add('The stack was never read') }
    Write-HpProblems "read-fails-${what}: ${sec}: $title" $p
  }
}

# ==== grow beside a run ==============================================================================================
$lockName = 'grow beside a held provision.lock is refused with no call that changes anything (plant sk26-grow-takes-no-lock)'
Invoke-DgCase 'lock' $lockName {
  param($h, $s)
  Initialize-DgHome $h
  Set-DgScenario $h $s (New-HpStack $stack 'UPDATE_COMPLETE' $hostId $type) 'running' $script:DgRoot
  $held = Hold-HpLock -H $h -Path (Get-HpLockFile $h 'agentspace')
  try { $r = Invoke-DgRun $h $s 'grow' } finally { $held.Dispose() }
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  Add-DgLastLineProblem $p $r "agentspace: A provisioning run or deploy for 'agentspace' is already running; no disk was changed."
  Add-DgNoChangeProblem $p @(Get-HpCalls $s)
  Write-HpProblems "lock: ${sec}: $lockName" $p
}

# ==== What goes on ====================================================================================================
# A disk command whose calls the stand-in's `disks` key answers, under the stack's answer $StackStep.
function Set-DgOpen($H, $S, [object]$StackStep) {
  $volume = @{ id = $diskVolume; project = 'agentspace'; platform = 'linux/arm64'; name = $disk; letter = ''; size = 64; iops = 3000; mbps = 125; instance = $hostId }
  Write-HpFile -H $H -Path (Join-Path $S.Dir 'ec2-disks.json') -Text (ConvertTo-Json -Compress -Depth 8 -InputObject @{ zone = $zone; devices = @('/dev/sda1', '/dev/sdf'); volumes = @($volume); changes = @{}; next = 0 })
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = @{ 'cloudformation describe-stacks' = @($StackStep); 'ec2 describe-snapshots' = @((New-HpStep '{"Snapshots":[]}')) }; rules = @(); disks = @{} }
}
function Get-DgOps($Calls, [string]$Operation) { @($Calls | Where-Object { $_['kind'] -ceq 'aws' -and $_['a'][1] -ceq $Operation }) }

foreach ($status in 'REVIEW_IN_PROGRESS', 'UPDATE_ROLLBACK_COMPLETE') {
  $tag = if ($status -ceq 'REVIEW_IN_PROGRESS') { 'plant sk27-review-refused' } else { 'no plant: a gate that refused it would refuse every update''s end, which the other disk files see' }
  $title = "disk -Add beside a stack in $status goes on and makes the disk ($tag)"
  Invoke-DgCase "goes-on-$($status.ToLowerInvariant())" $title {
    param($h, $s)
    Initialize-DgHome $h
    Set-DgOpen $h $s (New-HpStack $stack $status $hostId $type)
    $r = Invoke-DgRun $h $s 'add'
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if (@(Get-DgOps $calls 'create-volume').Count -ne 1) { $p.Add('No volume was made') }
    Write-HpProblems "goes-on-$($status.ToLowerInvariant()): ${sec}: $title" $p
  }
}

$noStackName = 'disk -Remove of a host that has no stack goes on and deletes the disk (plant sk28-no-stack-refused)'
Invoke-DgCase 'goes-on-no-stack' $noStackName {
  param($h, $s)
  Initialize-DgHome $h
  Set-DgOpen $h $s (New-HpNoStack $stack)
  $r = Invoke-DgRun $h $s 'remove'
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@(Get-DgOps $calls 'delete-volume').Count -ne 1) { $p.Add('The volume was not deleted') }
  Write-HpProblems "goes-on-no-stack: ${sec}: $noStackName" $p
}

$stoppedName = 'grow of a stopped host whose stack does not change asks for the larger root volume, as before (no plant: none made for this case)'
Invoke-DgCase 'goes-on-stopped' $stoppedName {
  param($h, $s)
  Initialize-DgHome $h
  Set-DgScenario $h $s (New-HpStack $stack 'UPDATE_COMPLETE' $hostId $type) 'stopped' $script:DgRoot
  $r = Invoke-DgRun $h $s 'grow'
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@(Get-DgOps $calls 'modify-volume').Count -ne 1) { $p.Add('There is not one modify-volume') }
  Write-HpProblems "goes-on-stopped: ${sec}: $stoppedName" $p
}

$listName = 'the list beside a stack that changes answers as ever and reads no stack (no plant: none made for this case)'
Invoke-DgCase 'goes-on-list' $listName {
  param($h, $s)
  Initialize-DgHome $h
  Set-DgScenario $h $s (New-HpStack $stack 'UPDATE_IN_PROGRESS' $hostId $type)
  $r = Invoke-DgRun $h $s 'list'
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@($calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation describe-stacks' }).Count -ne 0) { $p.Add('The list read the stack') }
  Write-HpProblems "goes-on-list: ${sec}: $listName" $p
}

# ==== A lease's disk in a run =========================================================================================
# A quick start makes no deploy, so the one read of the stack in it is the disk's. A full run first records what a quick
# start needs.
$runName = 'a quick start whose lease asks for a new disk, beside a stack that changes, makes no disk, logs the line, notes the disk and places the plain lease (plant sk9-run-asks-nothing)'
Invoke-DgCase 'run' $runName {
  param($h, $s)
  Initialize-DgHome $h
  New-HpClaudeMd $h
  $describe = New-DgInstance 'running'
  $first = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId $type)); 'cloudformation deploy' = @((New-HpStep "deploy-out`n")); 'ec2 describe-instances' = @($describe) }
  Write-HpFile -H $h -Path (Join-Path $s.Dir 'ec2-disks.json') -Text (ConvertTo-Json -Compress -Depth 8 -InputObject @{ zone = $zone; devices = @('/dev/sda1'); volumes = @(); changes = @{}; next = 0 })
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $first; rules = @(); disks = @{ instanceType = $type } }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
  if ($r.ExitCode -ne 0 -or [IO.File]::ReadAllText((Get-HpHostsFile $h)) -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { throw "the first run, a full one, exited $($r.ExitCode) and left no fingerprint" }
  $lease = [ordered]@{ id = $leaseId; project = 'agentspace'; state = 'pending'; platform = 'linux/arm64'; profile = 'agent-linux'; size = 'm'; disks = @([ordered]@{ name = $newDisk; gib = 64 }); ttl_seconds = 3600; created_at = '2026-12-30T00:00:00Z'; driver = 'ec2' }
  Set-HpLeases $h @((New-HpLeaseRecord -Id $plainId), $lease)
  Remove-HpPath -H $h -Path (Get-HpLogFile $h 'agentspace')
  $changing = @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_IN_PROGRESS' $hostId $type)); 'ec2 describe-instances' = @($describe) }
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $changing; rules = @(); disks = @{ instanceType = $type } }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  $log = Read-HpLog $h 'agentspace'
  if (@($log.Lines | Where-Object { $_.Raw -cmatch ' quick begun' }).Count -ne 1) { $p.Add('The second run was not a quick start') }
  if (@(Get-DgOps $calls 'create-volume').Count + @(Get-DgOps $calls 'attach-volume').Count + @(Get-DgOps $calls 'modify-volume').Count -ne 0) { $p.Add('A volume was made, attached or changed') }
  if (@($calls | Where-Object { [string]$_['disk'] -cne '' -and [string]$_['disk'] -cnotlike 'check *' }).Count -ne 0) { $p.Add('The host was asked for a step of a disk') }
  $line = @($log.Lines | Where-Object { $_.Raw -cmatch (' disk failed disk=' + $newDisk + ' reason=') })
  if ($line.Count -ne 1 -or $line[0].Raw -cnotmatch [regex]::Escape("The stack of host 'agentspace' is changing (UPDATE_IN_PROGRESS), so no disk was changed")) { $p.Add('There is not the one line disk failed of the disk with the changing message') }
  $note = Join-Path (Get-HpHostFolder $h 'agentspace') 'run-refused'
  $said = if (Test-Path -LiteralPath $note -PathType Leaf) { [IO.File]::ReadAllText($note) } else { '' }
  if ($said -cnotmatch ('\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + [regex]::Escape("This host's disks failed: $newDisk disk.") + "`n\z")) { $p.Add('The note does not name the disk as failed') }
  $states = @{}
  foreach ($l in @(Read-HpLeases $h)) { $states[[string]$l['id']] = [string]$l['state'] }
  if ($states[$leaseId] -cne 'pending') { $p.Add('The lease that asks for the disk is not pending') }
  if ($states[$plainId] -cne 'ready') { $p.Add('The plain lease was not placed') }
  Write-HpProblems "run: ${sec}: $runName" $p
}

Exit-ConformanceRun
