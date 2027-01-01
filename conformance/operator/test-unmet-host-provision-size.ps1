#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what v0.09 adds to the operator's `provision`: the run finds its instance type itself, at
# its deploy step, from the lease state file, and its step 9 logs what `place_pending` answers (docs/operator.md,
# "provision", steps 4 and 9, "Its log"; "Which checks show it", the rows that name E0.09-T04-S02; docs/state.md,
# "The lease state lock", "The host registry lock", "The order of the locks"; docs/driver.md, "A resizing run",
# "place_pending"), run through the test seam. Card #0206 (E0.09-T04-S02).
#
# EXPECTED TO FAIL AGAINST v0.08's OPERATOR, which finds no type and logs no `refused` or `left` line. A v0.09
# build MUST pass every result line.
#
# What it does: each case makes its own throwaway home with the stand-ins of
# conformance/operator/host-provision-common.ps1, seeds a host registry (a typed `ready` record, a `creating` one or
# none) and a lease state file whose times are set relative to the real clock, and runs `provision -Host <project>`.
# A case about the type ends the run at its start step, by a stand-in `aws` whose `ec2 describe-instances` fails, so
# that the deploy's arguments, its log line and the type it recorded are shown without the steps after it. The
# stand-in `aws` also tries `leases.lock` and `hosts.lock` at each call, and snapshots `hosts.json` at it.
# `place_pending`'s own placing decisions are driver.md's: this file's cases show only what the run logs of what the
# call returned, and the leases' records it left.
#
# Rows of "Which checks show it" and the results that show them (a result's name starts with its tag):
#   - `provision`'s lease state lock held past 30 seconds (pin P35): the `lock:` results.
#   - The lease state lock not takeable for another reason, a folder at its path: the `lockpath:` results.
#   - `provision`'s type against a seeded lease state file, and the locks (pin P26): the `type:` results, among them
#     `type: locks ...`, and the `failed:` results, a failed `cloudformation deploy` with and without a type.
#   - The lease state file not valid: the `leasefile:` results.
#   - The log lines `deploy done type=<type>`, `deploy failed type=<type> reason=...`, `deploy done` with no type, a
#     resize on a `ready` host with no fingerprint recorded running every step, and a failed deploy on it: the `log:`
#     and `resize:` results.
#   - A resize (D244 B4; E1.19-T01-S03, #0648): on a `ready` host whose fingerprint is the same and whose size alone
#     differs, the new type is deployed and the quick start made, and nothing else. The `resize:` results after a true
#     full run: up and down, and the run after; a run cut off in step 4; a failed deploy; a stale fingerprint; a deploy
#     that leaves another instance; no host free at the start; and on `windows/amd64` a plain size for a plain size, a
#     GPU that comes, one that goes, and a GPU size for another of the same GPU. Each names the plant it MUST fail
#     under (conformance/operator/plants, "The v1.19 resize plants"), or `(no plant: <why>)`.
#   - AWS's reason for a failed `cloudformation deploy`, read from the stack's events and logged as
#     `deploy aws reason=<reason>`, or not (D193 X6): the `reason:` results, each naming the plant it MUST fail
#     under, or `(no plant: <why>)`. `vl1-old-operation` reads the events of earlier operations too, and
#     `vl3-before-deploy` takes an operation begun before the run's deploy for the run's own.
#   - Step 9's lines (pin P37): the `place:` results.
#
# What E1.16-T02-S01 (#0608; D217 M1 to M3) changed: a Linux column is the C types, so a plain lease's type is c9g's, and
# a lease with memory_gib asks for the first C, M or R type at its vCPUs that has it. The `type:` results hold the run's
# type with memory, and the `place:` results that a run places only what its host meets, memory included, and refuses
# the rest beside a live lease with the message that names the memory.
#   - The removal before the read under both locks (the row of operator.md that maps to this page's part): the
#     `type: locks` results.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`,
# `scp` and `go`, made-up instance IDs. A result's reason never quotes a path or the program's output. A lock a case
# holds is held by this process, in the throwaway home, and released in a finally. A stand-in `aws` set never reaches
# a real one. The cases of a run cut off start the operator themselves and hold its process handle; they end it, with
# the stand-ins it started, by that handle alone.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-provision-size.ps1
[Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseDeclaredVarsMoreThanAssignments', 'stack', Justification = 'The windows/amd64 cases set it for the functions of gpu-setup-common.ps1, which read it')]
param([string]$Part = '*')
. (Join-Path $PSScriptRoot 'gpu-setup-common.ps1')
# gpu-setup-common.ps1, which dot-sources host-provision-common.ps1, sets $stack to the windows/amd64 host's. This
# file's own cases are linux/arm64's, and its windows/amd64 ones set it back in their own scope.
$winStack = $stack

$ErrorActionPreference = 'Stop'

# The fleet selects a group before it makes any of the group's throwaway homes.
function Invoke-SzHome([string]$Key, [string]$Name, [scriptblock]$Body) {
  if ($Key -like $Part) { Invoke-HpInHome -Name $Name -Body $Body }
}

$stack = 'agentspace-host-agentspace'
$oldTime = '2026-01-01T00:00:00Z'
$ec2Error = 'An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: You are not authorized to perform this operation.'
$deployFailed = 'Stack deploy failed; see the stack events in the console.'
$dsc = 'aws ec2 describe-instances'
# The call that names the host in the EC2 console, after a deploy that succeeded and after a placing step that made a lease ready.
$tag = 'aws ec2 create-tags'
# A linux host's full run up to its record: a host of either system is set up over two connections (#0647, #0652).
$startSteps = $script:HpRunHead

# ---- Seeds -----------------------------------------------------------------------------------------------------
function Get-SzId([int]$N) { '{0:x8}-0000-4000-8000-{1:x12}' -f $N, $N }
function Get-SzAlias([int]$N, [string]$Project = 'agentspace') { 'agentspace-{0}-{1:x8}' -f $Project, $N }
function Format-SzTime([DateTime]$T) { $T.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture) }
# One lease record, as the lease state file holds it. A `ready` record expires $ExpiresInMinutes from the real
# clock now (a negative value makes an expired one); -NoDriver leaves `driver` out.
function New-SzLease {
  param([Parameter(Mandatory)][int]$N, [string]$State = 'pending', [string]$Size = 'm', [string]$Project = 'agentspace', [string]$Driver = 'ec2', [switch]$NoDriver, [int]$ExpiresInMinutes = 60, [int]$Memory = 0)
  $r = [ordered]@{ id = (Get-SzId $N); project = $Project; state = $State; platform = 'linux/arm64'; profile = 'agent-linux'; size = $Size }
  if ($Memory -gt 0) { $r['memory_gib'] = $Memory }
  $r['ttl_seconds'] = 3600
  $r['created_at'] = '2026-11-21T00:00:00Z'
  if ($State -eq 'ready') {
    $r['expires_at'] = Format-SzTime ([DateTime]::UtcNow.AddMinutes($ExpiresInMinutes))
    $r['ssh'] = [ordered]@{ host_alias = (Get-SzAlias $N $Project); user = 'ubuntu' }
  }
  if ($State -eq 'released') { $r['released_at'] = '2026-11-21T00:10:00Z' }
  if ($State -eq 'unsatisfiable') { $r['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity.' }) }
  if (-not $NoDriver) { $r['driver'] = $Driver }
  $r
}
function Set-SzLeasesAt($H, [string]$Dir, $Records) {
  Write-HpFile -H $H -Path (Join-Path $Dir 'leases.json') -Text ((ConvertTo-Json -InputObject ([ordered]@{ version = 0; leases = @($Records | Where-Object { $null -ne $_ }) }) -Compress -Depth 8) + "`n")
}
# The host's record for a seed: `ready` holds the type `m9g.xlarge` (New-HpRecord gives every `ready` record one).
function New-SzSeedRecord([string]$Kind) {
  switch ($Kind) {
    'ready' { New-HpRecord 'agentspace' 'ready' $script:HpHostId $oldTime }
    'creating' { New-HpRecord 'agentspace' 'creating' '' $oldTime }
    default { $null }
  }
}
function Get-SzAws([string]$Kind, [string]$ReadBack, [hashtable]$Override = @{}) {
  $ds = switch ($Kind) {
    'swimcoach' { @((New-HpStack 'agentspace-host-swimcoach' 'UPDATE_COMPLETE' $script:HpBoxId -InstanceType $ReadBack)) }
    'new' { @((New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $script:HpHostId -InstanceType $ReadBack)) }
    default { @((New-HpStack $stack 'UPDATE_COMPLETE' $script:HpHostId -InstanceType $ReadBack)) }
  }
  $aws = @{ 'cloudformation describe-stacks' = $ds; 'cloudformation deploy' = @((New-HpStep "deploy-out`n")); 'ec2 describe-instances' = @((New-HpDescribe -Id $(if ($Kind -eq 'swimcoach') { $script:HpBoxId } else { $script:HpHostId }) -Type $ReadBack)) }
  foreach ($k in $Override.Keys) { $aws[$k] = $Override[$k] }
  $aws
}
function Get-SzLocks($H, [string]$StateDir) { @{ lease = (Join-Path $StateDir 'leases.lock'); hosts = (Join-Path $H.UserProfile '.agentspace\hosts.lock') } }
function Format-SzCanon($V) {
  if ($null -eq $V) { return 'null' }
  if ($V -is [System.Collections.IDictionary]) { return '{' + ((@($V.Keys | Sort-Object { [string]$_ } -CaseSensitive) | ForEach-Object { "`"$_`":" + (Format-SzCanon $V[$_]) }) -join ',') + '}' }
  if ($V -is [System.Collections.IEnumerable] -and $V -isnot [string]) { return '[' + ((@($V) | ForEach-Object { Format-SzCanon $_ }) -join ',') + ']' }
  ConvertTo-Json -InputObject $V -Compress
}
function Get-SzLeaseRecord([string]$Dir, [string]$Id) {
  $f = Join-Path $Dir 'leases.json'
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { return $null }
  try { foreach ($r in (ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable -DateKind String).leases) { if ($r['id'] -ceq $Id) { return $r } } } catch { }
  $null
}

# ---- Checks shared by the cases --------------------------------------------------------------------------------
# What a record holds after a run: its state, its instance ID ('' means none) and its instance_type ($null means none).
function Get-SzRecordProblems($H, [string]$Project, [string]$State, [string]$Id, $Type) {
  $p = [System.Collections.Generic.List[string]]::new()
  $rec = Get-HpRecord $H $Project
  if ($null -eq $rec) { $p.Add('The record is gone'); return $p.ToArray() }
  if ($rec['state'] -cne $State) { $p.Add("The record's state is '$($rec['state'])', not $State") }
  if ($Id) { if ($rec['instance_id'] -cne $Id) { $p.Add('The record does not hold the instance ID it should') } }
  elseif ($rec.ContainsKey('instance_id')) { $p.Add('The record holds an instance ID') }
  if ($null -eq $Type) { if ($rec.ContainsKey('instance_type')) { $p.Add('The record holds an instance_type, which it MUST NOT') } }
  elseif ($rec['instance_type'] -cne $Type) { $p.Add("The record's instance_type is not '$Type'") }
  if (@($rec.Keys | Where-Object { $_ -notin 'project', 'stack', 'state', 'instance_id', 'instance_type', 'last_attempt_at' }).Count -gt 0) { $p.Add('The record holds another member') }
  $p.ToArray()
}
# swimcoach's record, when the run was for another host, is as it was seeded.
function Get-SzSwimcoachProblems($H) {
  $b = Get-HpRecord $H 'swimcoach'
  if ($null -eq $b -or $b['state'] -cne 'ready' -or $b['instance_id'] -cne $script:HpBoxId -or $b['instance_type'] -cne 'm9g.xlarge') { return @('swimcoach''s record changed') }
  @()
}
# The deploy's overrides for a host of kind exists (its stack is there), new (made by the run) or swimcoach (swimcoach's
# host, a host like any other whose stack is there, D128), with $Want the type the run is to pass, or '' for none
# (operator.md, deploy, step 4; pin P32: InstanceType last).
function Get-SzDeployProblems($Calls, [string]$Kind, [string]$Want, $H) {
  $p = [System.Collections.Generic.List[string]]::new()
  $d = @($Calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation deploy' }) | Select-Object -First 1
  if (-not $d) { $p.Add('No cloudformation deploy was made'); return $p.ToArray() }
  $a = @($d['a'])
  $i = [Array]::IndexOf($a, '--parameter-overrides')
  $tail = if ($i -ge 0) { @($a | Select-Object -Skip ($i + 1)) } else { @() }
  switch ($(if ($Kind -eq 'swimcoach') { 'exists' } else { $Kind })) {
    'exists' {
      if ($Want) { if ($i -lt 0 -or ($tail -join [char]0) -cne "InstanceType=$Want") { $p.Add("The deploy of a stack that exists does not pass InstanceType=$Want alone") } }
      elseif ($i -ge 0) { $p.Add('The deploy of a stack that exists, given no type, passes parameter overrides') }
    }
    'new' {
      $caPub = [IO.File]::ReadAllText((Join-Path $H.UserProfile '.agentspace\ca\agentspace_ca.pub')).Trim()
      $caKey = ($caPub -split '\s+')[0..1] -join ' '
      $wantArgs = @("SshPublicKey=$($script:HpKeyLine)", 'SubnetId=SUBNET_VALUE', 'VpcId=VPC_VALUE', "HostName=$stack", "CaPublicKey=$caKey", "ImageId=$($script:HpImage)")
      if ($Want) { $wantArgs += "InstanceType=$Want" }
      if ($i -lt 0 -or ($tail -join [char]0) -cne ($wantArgs -join [char]0)) { $p.Add('The deploy of a stack it creates does not pass the creation parameters, then ImageId=<image>, then InstanceType=<type> last when a type was found') }
    }
  }
  $p.ToArray()
}

# ---- A case about the type found --------------------------------------------------------------------------------
# $C: N (the name), Seed (ready, creating or none), Kind (exists, new or swimcoach), Leases (a scriptblock giving the lease
# records, or $null for no lease state file), Want (the type the run is to pass, or empty for none), Locks (adds the
# result about the removal and the locks), StateSub (a folder under the home that AGENTSPACE_STATE_DIR names) and
# Extra (a scriptblock taking the home, the state folder and the problems list, for this case's own checks), and Stopped (no
# live lease of the host is in the file, so the end of the run stops it; D252 A9).
# The run ends at its start step, which fails, so a `ready` host stays `ready` and a `creating` one is `failed`.
function Test-SzType($C) {
  $kind = if ($C.Kind) { $C.Kind } else { 'exists' }
  Invoke-SzHome 'types' -Name "type: $($C.N)" -Body {
    param($h, $s)
    $project = if ($kind -eq 'swimcoach') { 'swimcoach' } else { 'agentspace' }
    $stateDir = if ($C.StateSub) { Join-Path $h.UserProfile $C.StateSub } else { $h.StateDir }
    $rb = if ($C.Want) { $C.Want } else { 'm9g.large' }
    $records = @(if ($kind -ne 'swimcoach') { New-SzSeedRecord $C.Seed | Where-Object { $_ } })
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records $records)
    if ($C.Leases) { Set-SzLeasesAt $h $stateDir (& $C.Leases) }
    $leasesBefore = Get-HpFileBytes (Join-Path $stateDir 'leases.json')
    $aws = Get-SzAws $kind $rb @{ 'ec2 describe-instances' = @((New-HpStep '' $ec2Error 254)) }
    Set-HpScenario -H $h -S $s -LockProject $project -Scenario @{ aws = $aws; rules = @(); locks = (Get-SzLocks $h $stateDir) }
    $extra = @{}
    if ($C.StateSub) { $extra['AGENTSPACE_STATE_DIR'] = $stateDir }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', $project) -Extra $extra
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h $project

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    # The deploy makes the existence check first, and a stack the run creates is given its platform's image, read once
    # after the check (pin L2). One that is there, with an instance ID in the host's record, has that instance read
    # once before the deploy (D252 A6). A deploy that succeeded is followed by the call that names the host.
    $look = @(if ($kind -eq 'swimcoach' -or ($kind -eq 'exists' -and $C.Seed -eq 'ready')) { $script:HpLookCall })
    $wantSeq = if ($kind -eq 'new') { @('aws cloudformation describe-stacks', 'aws ssm get-parameter', 'aws cloudformation describe-stacks', 'aws cloudformation deploy', 'aws cloudformation describe-stacks', $tag, $dsc) } else { @('aws cloudformation describe-stacks') + $look + @('aws cloudformation deploy', 'aws cloudformation describe-stacks', $tag, $dsc) }
    if ($C.Stopped) { $wantSeq += 'aws ec2 stop-instances' }
    if (((Get-HpSequence $calls) -join ',') -cne ($wantSeq -join ',')) { $p.Add("The calls are not the deploy's and the start's up to its failure$(if ($C.Stopped) { ', then the stop of a host that no lease wants' }) ($($calls.Count) calls)") }
    foreach ($m in (Get-HpSharedReadProblems $calls $(if ($kind -eq 'new') { 'Create' } else { 'Update' }))) { $p.Add($m) }
    foreach ($m in (Get-SzDeployProblems $calls $kind $C.Want $h)) { $p.Add($m) }
    Write-HpProblems "type: $($C.N): the deploy passes $(if ($C.Want) { "InstanceType=$($C.Want)" } else { 'no InstanceType' })" $p

    $p = New-HpProblems
    if ((Get-HpLogShape $log) -cne 'run begun,deploy done,start failed') { $p.Add('The log''s lines are not: run begun, deploy done, start failed') }
    else {
      $wantRest = if ($C.Want) { " type=$($C.Want)" } else { '' }
      if ($log.Lines[1].Rest -cne $wantRest) { $p.Add($(if ($C.Want) { 'The deploy line is not deploy done type=<the type the run passed>' } else { 'The deploy line is not deploy done with no type field' })) }
    }
    $wantState = if ($kind -eq 'new') { 'failed' } else { 'ready' }
    $wantId = if ($kind -eq 'swimcoach') { $script:HpBoxId } else { $script:HpHostId }
    foreach ($m in (Get-SzRecordProblems $h $project $wantState $wantId $null)) { $p.Add($m) }
    if ($kind -ne 'swimcoach') { foreach ($m in (Get-SzSwimcoachProblems $h)) { $p.Add($m) } }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Join-Path $stateDir 'leases.json')) $leasesBefore)) { $p.Add('The lease state file changed: the deploy step writes nothing to it') }
    if ($C.Extra) { & $C.Extra $h $stateDir $p }
    Write-HpProblems "type: $($C.N): the log's deploy line, and the failed machine read leaves the record without a type" $p

    if ($C.Locks) {
      $p = New-HpProblems
      if ($calls.Count -eq 0) { $p.Add('No call was made') }
      else {
        $at = Get-HpRecordFromText (Get-HpSnapshotText $s $calls[0]['n']) $project
        if ($null -eq $at) { $p.Add('No record at the first call') }
        else {
          if ($at.ContainsKey('instance_type')) { $p.Add('The record still held its instance_type at the first call to AWS') }
          if ($at['state'] -cne $(if ($kind -eq 'new') { 'creating' } else { 'ready' })) { $p.Add('The record''s state is not the run''s own at the first call') }
          if ($kind -ne 'new' -and $at['instance_id'] -cne $wantId) { $p.Add('The removal changed the instance ID: it changes nothing else in the record') }
          if (@($at.Keys | Where-Object { $_ -notin 'project', 'stack', 'state', 'instance_id', 'last_attempt_at' }).Count -gt 0) { $p.Add('The record holds another member at the first call') }
        }
        foreach ($call in $calls) {
          if ($call['locks']['lease'] -ne $false) { $p.Add("leases.lock was not free, or not there, at call $($call['n'])"); break }
          if ($call['locks']['hosts'] -ne $false) { $p.Add("hosts.lock was not free, or not there, at call $($call['n'])"); break }
        }
      }
      Write-HpProblems "type: locks: $($C.N): the record's instance_type is removed before the stand-in aws is first called, and leases.lock and hosts.lock are both free at every call (steps 4.1 to 4.4; pin P26)" $p
    }
  }
}

# ---- A case in which the deploy step fails before any call to AWS ---------------------------------------------------
# $C: Tag, N, Seed (ready or creating), Target (lock or file: which path the message names), Setup (a scriptblock that
# takes the home and the state folder, makes the failure, and returns a held lock's stream or nothing), Pattern (the
# message, without its prefix, as a regular expression with a path group p), KeepType (the record keeps its
# instance_type), MinSeconds (the run is to take at least that long) and StateSub.
function Test-SzEarly($C) {
  Invoke-SzHome 'early' -Name "$($C.Tag): $($C.N)" -Body {
    param($h, $s)
    $stateDir = if ($C.StateSub) { Join-Path $h.UserProfile $C.StateSub } else { $h.StateDir }
    $target = Join-Path $stateDir $(if ($C.Target -eq 'lock') { 'leases.lock' } else { 'leases.json' })
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-SzSeedRecord $C.Seed))
    Set-SzLeasesAt $h $stateDir @((New-SzLease 1 -Size 'l'))
    $held = $null
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $t0 = [DateTime]::UtcNow
    try {
      $held = & $C.Setup $h $stateDir
      $leasesBefore = Get-HpFileBytes (Join-Path $stateDir 'leases.json')
      Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-SzAws 'exists' 'm9g.2xlarge'); rules = @(); locks = (Get-SzLocks $h $stateDir) }
      $extra = @{}
      if ($C.StateSub) { $extra['AGENTSPACE_STATE_DIR'] = $stateDir }
      $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Extra $extra
    } finally { if ($held) { $held.Dispose() } }
    $clock.Stop()
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $msg = ''
    $m = if ($lines.Count -gt 0) { [regex]::Match($lines[-1], '^agentspace: (?<msg>' + $C.Pattern.TrimStart('^') + ')') } else { $null }
    if ($null -eq $m -or -not $m.Success) { $p.Add('The last line of stderr is not agentspace: <the message>') }
    else {
      $msg = $m.Groups['msg'].Value
      if (-not (Test-HpSamePath $m.Groups['p'].Value $target)) { $p.Add('The message does not name the full path of the file at fault') }
    }
    if ($C.MinSeconds -and $clock.Elapsed.TotalSeconds -lt $C.MinSeconds) { $p.Add('It gave up before the lock''s 30 seconds') }
    Write-HpProblems "$($C.Tag): $($C.N): exit 1 with the message as stderr's last line" $p

    $p = New-HpProblems
    if ($calls.Count -ne 0) { $p.Add("The stand-ins recorded $($calls.Count) calls: the step fails before any call") }
    if ((Get-HpLogShape $log) -cne 'run begun,deploy failed') { $p.Add('The log''s lines are not: run begun, deploy failed') }
    else {
      $dl = $log.Lines[1]
      if ($dl.Rest -cne " reason=$msg") { $p.Add('The deploy line is not deploy failed reason=<the message without its prefix>, with no type field') }
      if (-not (Test-HpTimeBetween $dl.Time $t0 $t1)) { $p.Add('The deploy line''s time is not the time it was written') }
    }
    Write-HpProblems "$($C.Tag): $($C.N): the run's one deploy line is deploy failed reason=<message>, with no type field, and no call to AWS, ssh or scp is made" $p

    $p = New-HpProblems
    $rec = Get-HpRecord $h 'agentspace'
    if ($C.Seed -eq 'ready') {
      foreach ($x in (Get-SzRecordProblems $h 'agentspace' 'ready' $script:HpHostId $(if ($C.KeepType) { 'm9g.xlarge' } else { $null }))) { $p.Add($x) }
    } else {
      foreach ($x in (Get-SzRecordProblems $h 'agentspace' 'failed' '' $null)) { $p.Add($x) }
    }
    if ($null -ne $rec -and -not (Test-HpTimeBetween $rec['last_attempt_at'] $t0 $t1)) { $p.Add('last_attempt_at is not the time of this run''s start') }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Join-Path $stateDir 'leases.json')) $leasesBefore)) { $p.Add('The lease state file changed: the lease was not left pending, as it was') }
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held after the run ended') }
    if (@($log.Lines | Where-Object { $_.Step -eq 'place' -or ($_.Step -eq 'run' -and $_.Outcome -eq 'done') }).Count -gt 0) { $p.Add('The log holds a place line or run done after a failed step') }
    Write-HpProblems "$($C.Tag): $($C.N): $(if ($C.Seed -eq 'ready') { "a ready host is left ready, $(if ($C.KeepType) { 'its instance_type kept' } else { 'its record without instance_type' })" } else { 'a creating host is recorded failed' }), the leases are left pending and the file as it was" $p
  }
}

# ---- The lease state lock (pin P35) ----------------------------------------------------------------------------
$heldPattern = '^The lease state lock (?<p>.+) is held by another program; try again\.$'
$cannotPattern = '^Cannot take (?<p>.+?): .+\.$'
foreach ($seed in 'ready', 'creating') {
  Test-SzEarly @{
    Tag = 'lock'; N = "leases.lock held past its 30 seconds, for a $seed host"; Seed = $seed; Target = 'lock'; KeepType = $true; MinSeconds = 25
    Setup = { param($h, $dir) Hold-HpLock -H $h -Path (Join-Path $dir 'leases.lock') }; Pattern = $heldPattern
  }
  Test-SzEarly @{
    Tag = 'lockpath'; N = "a folder at leases.lock's path, for a $seed host"; Seed = $seed; Target = 'lock'; KeepType = $true
    Setup = { param($h, $dir) $f = Join-Path $dir 'leases.lock'; New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $f) | Out-Null }; Pattern = $cannotPattern
  }
}
Test-SzEarly @{
  N = 'a folder at the lock path in the folder AGENTSPACE_STATE_DIR names'; Tag = 'lockpath'; Seed = 'ready'; Target = 'lock'; KeepType = $true; StateSub = 'moved-state'
  Setup = { param($h, $dir) $f = Join-Path $dir 'leases.lock'; New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $f) | Out-Null }; Pattern = $cannotPattern
}

# ---- The lease state file not valid ----------------------------------------------------------------------------
$unreadable = '^The lease state file (?<p>.+) cannot be read: .+\.$'
foreach ($seed in 'ready', 'creating') {
  Test-SzEarly @{
    Tag = 'leasefile'; N = "bad JSON, for a $seed host"; Seed = $seed; Target = 'file'; KeepType = $false; Pattern = $unreadable
    Setup = { param($h, $dir) Write-HpFile -H $h -Path (Join-Path $dir 'leases.json') -Text '{"version":0,"leases":[' }
  }
  Test-SzEarly @{
    Tag = 'leasefile'; N = "two records with one id, for a $seed host"; Seed = $seed; Target = 'file'; KeepType = $false; Pattern = $unreadable
    Setup = { param($h, $dir) Set-SzLeasesAt $h $dir @((New-SzLease 1 -Size 'l'), (New-SzLease 1 -Size 's')) }
  }
  Test-SzEarly @{
    Tag = 'leasefile'; N = "a folder at its path, for a $seed host"; Seed = $seed; Target = 'file'; KeepType = $false; Pattern = $unreadable
    Setup = { param($h, $dir) $f = Join-Path $dir 'leases.json'; Remove-HpPath -H $h -Path $f; New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $f) | Out-Null }
  }
}

# ---- The type found, against a seeded lease state file ------------------------------------------------------------
Test-SzType @{
  N = 'pending s and l give c9g.2xlarge'; Seed = 'ready'; Want = 'c9g.2xlarge'; Locks = $true
  Leases = { @((New-SzLease 1 -Size 's'), (New-SzLease 2 -Size 'l')) }
}
Test-SzType @{
  N = 'a pending m alone gives c9g.xlarge'; Seed = 'ready'; Want = 'c9g.xlarge'
  Leases = { @((New-SzLease 1 -Size 'm')) }
}
Test-SzType @{
  N = 'a pending 2xl alone gives c9g.8xlarge'; Seed = 'ready'; Want = 'c9g.8xlarge'
  Leases = { @((New-SzLease 1 -Size '2xl')) }
}
Test-SzType @{
  N = 'a pending 4xl alone gives c9g.16xlarge (D206 G4d)'; Seed = 'ready'; Want = 'c9g.16xlarge'
  Leases = { @((New-SzLease 1 -Size '4xl')) }
}
Test-SzType @{
  N = 'a pending xxl alone gives no type'; Seed = 'ready'; Want = ''; Locks = $true
  Leases = { @((New-SzLease 1 -Size 'xxl')) }
}
Test-SzType @{
  N = 'a pending lease of a size in SIZES beside one outside it: only the first counts'; Seed = 'ready'; Want = 'c9g.large'
  Leases = { @((New-SzLease 1 -Size 'xxl'), (New-SzLease 2 -Size 's')) }
}
Test-SzType @{
  N = 'a pending l whose driver is not the EC2 driver''s name, or that has none, is ignored'; Seed = 'ready'; Want = 'c9g.large'
  Leases = { @((New-SzLease 1 -Size 'l' -Driver 'other'), (New-SzLease 2 -Size 'xl' -NoDriver), (New-SzLease 3 -Size 's')) }
}
Test-SzType @{
  N = 'a pending l whose driver is not the EC2 driver''s name, alone, gives no type'; Seed = 'ready'; Want = ''
  Leases = { @((New-SzLease 1 -Size 'l' -Driver 'other'), (New-SzLease 2 -Size 'l' -NoDriver)) }
}
Test-SzType @{
  N = 'another project''s pending l, and its live ready lease, are ignored'; Seed = 'ready'; Want = 'c9g.large'
  Leases = { @((New-SzLease 1 -Size 'xl' -Project 'other'), (New-SzLease 2 -State 'ready' -Size 'm' -Project 'other'), (New-SzLease 3 -Size 's')) }
}
Test-SzType @{
  N = 'a live ready lease beside a pending l gives no type, and the deploy still records the type it reads back'; Seed = 'ready'; Want = ''; Locks = $true
  Leases = { @((New-SzLease 1 -State 'ready' -Size 'm'), (New-SzLease 2 -Size 'l')) }
}
Test-SzType @{
  N = 'an expired ready record beside a pending l does not count, so the type is given'; Seed = 'ready'; Want = 'c9g.2xlarge'
  Leases = { @((New-SzLease 1 -State 'ready' -Size 'm' -ExpiresInMinutes -60), (New-SzLease 2 -Size 'l')) }
}
Test-SzType @{
  N = 'released and unsatisfiable records are ignored'; Seed = 'ready'; Want = ''; Stopped = $true
  Leases = { @((New-SzLease 1 -State 'released' -Size 'l'), (New-SzLease 2 -State 'unsatisfiable' -Size 'xl')) }
}
Test-SzType @{
  N = 'no lease state file gives no type and the run goes on'; Seed = 'ready'; Want = ''; Locks = $true
  Leases = $null
  Extra = { param($h, $dir, $p) if (Test-Path -LiteralPath (Join-Path $dir 'leases.json')) { $p.Add('The run made a lease state file') } }
}
Test-SzType @{
  N = 'AGENTSPACE_STATE_DIR moves the file read and the lock taken'; Seed = 'ready'; Want = 'c9g.4xlarge'; StateSub = 'moved-state'
  Leases = { @((New-SzLease 1 -Size 'xl')) }
  Extra = {
    param($h, $dir, $p)
    if (-not (Test-Path -LiteralPath (Join-Path $dir 'leases.lock') -PathType Leaf)) { $p.Add('No leases.lock in the folder AGENTSPACE_STATE_DIR names: the lock was not taken there') }
    if (Test-Path -LiteralPath (Join-Path $h.StateDir 'leases.lock')) { $p.Add('A leases.lock was made in the default state folder') }
  }
}
Test-SzType @{
  N = 'a host that is being made takes its type too, last of its creation parameters'; Seed = 'none'; Kind = 'new'; Want = 'c9g.4xlarge'
  Leases = { @((New-SzLease 1 -Size 'xl')) }
}
Test-SzType @{
  N = '-Host swimcoach finds swimcoach''s leases, and its deploy passes its type alone, as any host''s stack that exists'; Seed = 'none'; Kind = 'swimcoach'; Want = 'c9g.2xlarge'; Locks = $true
  Leases = { @((New-SzLease 1 -Size 'xl' -Project 'agentspace'), (New-SzLease 2 -Size 'l' -Project 'swimcoach'), (New-SzLease 3 -Size 's' -Project 'swimcoach')) }
}
Test-SzType @{
  N = '-Host swimcoach with no pending lease of its own passes no type'; Seed = 'none'; Kind = 'swimcoach'; Want = ''; Stopped = $true
  Leases = { @((New-SzLease 1 -Size 'xl' -Project 'agentspace')) }
}

# The run's type with memory (#0608; D217 M2, M3), by the story's examples.
Test-SzType @{
  N = 'a pending m with 16 GiB gives m9g.xlarge (plant mm1-memory-not-met)'; Seed = 'ready'; Want = 'm9g.xlarge'
  Leases = { @((New-SzLease 1 -Size 'm' -Memory 16)) }
}
Test-SzType @{
  N = 'a pending m with 32 GiB beside a plain l gives m9g.2xlarge, 8 vCPUs and 32 GiB (plant mm1-memory-not-met)'; Seed = 'ready'; Want = 'm9g.2xlarge'
  Leases = { @((New-SzLease 1 -Size 'm' -Memory 32), (New-SzLease 2 -Size 'l')) }
}
Test-SzType @{
  N = 'a pending s with 16 GiB beside a plain m gives m9g.xlarge (plant mm1-memory-not-met)'; Seed = 'ready'; Want = 'm9g.xlarge'
  Leases = { @((New-SzLease 1 -Size 's' -Memory 16), (New-SzLease 2 -Size 'm')) }
}
Test-SzType @{
  N = 'a pending m with 32 GiB alone gives r9g.xlarge (plant mm1-memory-not-met)'; Seed = 'ready'; Want = 'r9g.xlarge'
  Leases = { @((New-SzLease 1 -Size 'm' -Memory 32)) }
}
Test-SzType @{
  N = 'a pending m with 8 GiB, its size''s own, gives c9g.xlarge'; Seed = 'ready'; Want = 'c9g.xlarge'
  Leases = { @((New-SzLease 1 -Size 'm' -Memory 8)) }
}

# ---- A failed cloudformation deploy, with a type found and with none, and the log's failed line -------------------
# The record's instance_type was removed by step 4.2, and a deploy that fails leaves it so (operator.md, provision,
# When step 4, 5, 6 or 7 fails; pin P30). The leases stay pending, the exit is 1, and the host stays ready.
foreach ($fc in @(@{ N = 'with a type found'; Want = 'c9g.2xlarge'; Leases = { @((New-SzLease 1 -Size 'l')) } }, @{ N = 'with no type found'; Want = ''; Leases = $null })) {
  Invoke-SzHome 'failed' -Name "failed: a failed cloudformation deploy, $($fc.N)" -Body {
    param($h, $s)
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-SzSeedRecord 'ready'))
    if ($fc.Leases) { Set-SzLeasesAt $h $h.StateDir (& $fc.Leases) }
    $leasesBefore = Get-HpFileBytes (Join-Path $h.StateDir 'leases.json')
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-SzAws 'exists' 'm9g.large' @{ 'cloudformation deploy' = @((New-HpStep '' '' 255)) }); rules = @(); locks = (Get-SzLocks $h $h.StateDir) }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $deployFailed") { $p.Add('The last line of stderr is not the deploy''s failure message') }
    if ((Get-HpSequence $calls) -join ',' -cne "aws cloudformation describe-stacks,$($script:HpLookCall),aws cloudformation deploy,aws cloudformation describe-stack-events") { $p.Add('The calls are not the existence check, the read of the instance, the deploy and the read of the stack''s events') }
    foreach ($m in (Get-SzDeployProblems $calls 'exists' $fc.Want $h)) { $p.Add($m) }
    Write-HpProblems "failed: a failed cloudformation deploy, $($fc.N): exit 1 with the deploy's message last, and the deploy was passed $(if ($fc.Want) { "InstanceType=$($fc.Want)" } else { 'no InstanceType' })" $p

    $p = New-HpProblems
    if ((Get-HpLogShape $log) -cne 'run begun,deploy failed') { $p.Add('The log''s lines are not: run begun, deploy failed') }
    else {
      $wantRest = $(if ($fc.Want) { " type=$($fc.Want)" } else { '' }) + " reason=$deployFailed"
      if ($log.Lines[1].Rest -cne $wantRest) { $p.Add($(if ($fc.Want) { 'The line is not deploy failed type=<type> reason=<message>, with the field in its place' } else { 'The line is not deploy failed reason=<message>, with no type field' })) }
      if (-not (Test-HpTimeBetween $log.Lines[1].Time $t0 $t1)) { $p.Add('The failed line''s time is not the time it was written') }
    }
    Write-HpProblems "log: deploy failed $(if ($fc.Want) { 'type=<type> ' })reason=<message> ($($fc.N))" $p

    $p = New-HpProblems
    foreach ($m in (Get-SzRecordProblems $h 'agentspace' 'ready' $script:HpHostId $null)) { $p.Add($m) }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Join-Path $h.StateDir 'leases.json')) $leasesBefore)) { $p.Add('The lease state file changed: the leases were not left pending') }
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held after the run ended') }
    Write-HpProblems "failed: a failed cloudformation deploy, $($fc.N): the record is still ready, without instance_type, and the leases are pending" $p
  }
}

# ---- AWS's reason for a failed deploy (D193 X6; operator.md, provision, step 4) -----------------------------------
# A resize, or a creation, past the account's vCPU limit says so in the stack's events alone. The events are newest
# first, as describe-stack-events answers them. The stack's own events are of type AWS::CloudFormation::Stack with a
# PhysicalResourceId equal to their StackId; every ID is made up, and built from parts so that no line holds one whole.
# The operator takes an operation for its own only when the event that began it is stamped no earlier than 60 seconds
# before its deploy, by the real clock. So each event's Timestamp is written as its case runs, in the form the AWS CLI
# prints: the run's own operation after now, an older one (-Old) hours before. -NoTimestamp leaves it out.
$szStackId = 'arn:aws:cloudformation:us-east-2:' + ('0' * 12) + ':stack/' + $stack + '/00000000-0000-0000-0000-000000000000'
$szVcpu = 'You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. (Service: Ec2, Status Code: 400, Request ID: 00000000-0000-0000-0000-000000000000)'
function New-SzEvent([string]$Logical, [string]$Status, [string]$Reason = '', [switch]$Old, [switch]$NoTimestamp) {
  $isStack = $Logical -ceq $stack
  $e = [ordered]@{
    StackId = $szStackId; LogicalResourceId = $Logical
    PhysicalResourceId = $(if ($isStack) { $szStackId } else { "made-up-$Logical" })
    ResourceType = $(if ($isStack) { 'AWS::CloudFormation::Stack' } else { 'AWS::EC2::Instance' })
    ResourceStatus = $Status
  }
  if ($Reason) { $e['ResourceStatusReason'] = $Reason }
  # Not a member of the answer: New-SzEventsStep turns it into the Timestamp.
  $e['Age'] = $(if ($NoTimestamp) { 'none' } elseif ($Old) { 'old' } else { 'own' })
  $e
}
function New-SzEventsStep([object[]]$Events) {
  $now = [DateTime]::UtcNow
  $stamped = @(foreach ($e in $Events) {
      $out = [ordered]@{}
      foreach ($k in $e.Keys) { if ($k -cne 'Age') { $out[$k] = $e[$k] } }
      if ($e['Age'] -cne 'none') {
        $at = if ($e['Age'] -ceq 'old') { $now.AddHours(-6) } else { $now.AddMinutes(10) }
        $out['Timestamp'] = $at.ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
      }
      $out
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ StackEvents = $stamped })
}

# $C: N, Kind (exists, a resize of a ready host, or new, a creation), Events (the events of the stand-in's answer to
# describe-stack-events) or Step (the whole answer), Reason (the text of the `deploy aws` line, or $null for no such line) and Tag. A pending
# 2xl lease makes the run pass c9g.8xlarge, and cloudformation deploy fails.
function Test-SzReason($C) {
  Invoke-SzHome 'reason' -Name "reason: $($C.N)" -Body {
    param($h, $s)
    $new = $C.Kind -ceq 'new'
    $records = @(if (-not $new) { New-SzSeedRecord 'ready' })
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records $records)
    Set-SzLeasesAt $h $h.StateDir @((New-SzLease 1 -Size '2xl'))
    $step = if ($C.ContainsKey('Events')) { New-SzEventsStep $C.Events } else { $C.Step }
    $aws = Get-SzAws $C.Kind 'm9g.xlarge' @{ 'cloudformation deploy' = @((New-HpStep '' '' 255)); 'cloudformation describe-stack-events' = @($step) }
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @(); locks = (Get-SzLocks $h $h.StateDir) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr

    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $deployFailed") { $p.Add('The last line of stderr is not the deploy''s failure message') }
    $wantSeq = @('aws cloudformation describe-stacks') + @(if ($new) { 'aws ssm get-parameter', 'aws cloudformation describe-stacks' } else { $script:HpLookCall }) + @('aws cloudformation deploy', 'aws cloudformation describe-stack-events')
    if (((Get-HpSequence $calls) -join ',') -cne ($wantSeq -join ',')) { $p.Add("The calls are not the existence check$(if ($new) { ', the image read' }), the deploy and one read of the stack's events ($($calls.Count) calls)") }
    else {
      $wantArgs = "cloudformation describe-stack-events --region us-east-2 --output json --stack-name $stack --max-items 100 --cli-connect-timeout 5 --cli-read-timeout 10"
      if ((@($calls[-1]['a']) -join ' ') -cne $wantArgs) { $p.Add('The read of the stack''s events does not have the arguments operator.md gives it, in their order') }
      foreach ($m in (Get-HpSharedReadProblems $calls $(if ($new) { 'Create' } else { 'Update' }))) { $p.Add($m) }
      $dc = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation deploy' }) | Select-Object -First 1
      if (@($dc['a'])[-1] -cne 'InstanceType=c9g.8xlarge') { $p.Add('The deploy was not passed InstanceType=c9g.8xlarge last') }
    }
    Write-HpProblems "reason: $($C.N): exit 1 with the deploy's message last, and one read of the stack's events after the failed deploy, with its limits (no plant: no plant changes this run's calls)" $p

    $p = New-HpProblems
    $wantShape = if ($null -ne $C.Reason) { 'run begun,deploy aws,deploy failed' } else { 'run begun,deploy failed' }
    if ((Get-HpLogShape $log) -cne $wantShape) { $p.Add("The log's lines are not: $wantShape") }
    else {
      if ($null -ne $C.Reason -and $log.Lines[1].Rest -cne " reason=$($C.Reason)") { $p.Add('The deploy aws line''s reason is not the one the events give') }
      if ($log.Lines[-1].Rest -cne " type=c9g.8xlarge reason=$deployFailed") { $p.Add('The deploy failed line is not as it is with no read') }
    }
    $rec = Get-HpRecord $h 'agentspace'
    $wantState = if ($new) { 'failed' } else { 'ready' }
    if ($null -eq $rec -or $rec['state'] -cne $wantState -or $rec.ContainsKey('instance_type')) { $p.Add("The record is not left $wantState with no instance_type") }
    Write-HpProblems "reason: $($C.N): $(if ($null -ne $C.Reason) { 'deploy aws reason=<reason> just before the deploy failed line, which is unchanged' } else { 'no deploy aws line, and the same failure' }) $($C.Tag)" $p
  }
}
# The newest failure of the operation is a cancellation that the refusal caused, the oldest with a reason is the
# refusal, and one older still has none. Below the event that began the operation, the operation before failed too.
$szResize = @(
  (New-SzEvent $stack 'UPDATE_ROLLBACK_COMPLETE'),
  (New-SzEvent $stack 'UPDATE_ROLLBACK_IN_PROGRESS' 'The following resource(s) failed to update: [Instance].'),
  (New-SzEvent 'Alarm' 'UPDATE_FAILED' 'Resource update cancelled'),
  (New-SzEvent 'Instance' 'UPDATE_FAILED' $szVcpu),
  (New-SzEvent 'Instance' 'UPDATE_FAILED'),
  (New-SzEvent 'Instance' 'UPDATE_IN_PROGRESS'),
  (New-SzEvent $stack 'UPDATE_IN_PROGRESS' 'User Initiated'),
  (New-SzEvent $stack 'UPDATE_ROLLBACK_COMPLETE' -Old),
  (New-SzEvent 'Instance' 'UPDATE_FAILED' 'A reason of an older operation.' -Old),
  (New-SzEvent $stack 'UPDATE_IN_PROGRESS' 'User Initiated' -Old))
Test-SzReason @{ N = 'a resize refused past the vCPU limit logs AWS''s reason, the oldest failure of this operation'; Kind = 'exists'; Events = $szResize; Reason = $szVcpu; Tag = '(plant vl1-old-operation)' }
# A creation begins with CREATE_IN_PROGRESS, its rollback's ROLLBACK_IN_PROGRESS begins nothing, and a control
# character of the reason is written `?`.
$szCreate = @(
  (New-SzEvent $stack 'ROLLBACK_IN_PROGRESS' 'The following resource(s) failed to create: [Instance].'),
  (New-SzEvent 'Instance' 'CREATE_FAILED' "Made up:`n`ttwo controls."),
  (New-SzEvent $stack 'CREATE_IN_PROGRESS' 'User Initiated'),
  (New-SzEvent $stack 'REVIEW_IN_PROGRESS' 'User Initiated'))
Test-SzReason @{ N = 'a creation''s reason is read back to CREATE_IN_PROGRESS, past its rollback''s event, with each control character written ?'; Kind = 'new'; Events = $szCreate; Reason = 'Made up:??two controls.'; Tag = '(no plant: the events hold no older operation)' }
# The read stops short of the event that began the operation: what it holds could be an older operation's.
Test-SzReason @{ N = 'with the event that began the operation not within what was read, there is no line'; Kind = 'exists'; Events = @($szResize[0..5]); Reason = $null; Tag = '(plant vl1-old-operation)' }
# A deploy refused before its change set runs adds no event, so the stack's newest operation is an older one.
$szRefused = @(
  (New-SzEvent $stack 'UPDATE_ROLLBACK_COMPLETE' -Old),
  (New-SzEvent $stack 'UPDATE_ROLLBACK_IN_PROGRESS' 'The following resource(s) failed to update: [Instance].' -Old),
  (New-SzEvent 'Instance' 'UPDATE_FAILED' 'A reason of an older operation.' -Old),
  (New-SzEvent $stack 'UPDATE_IN_PROGRESS' 'User Initiated' -Old))
Test-SzReason @{ N = 'a deploy refused before its change set, over a stack whose newest operation is an older failed one, gives no line and the same failure'; Kind = 'exists'; Events = $szRefused; Reason = $null; Tag = '(plants vl1-old-operation, vl3-before-deploy)' }
$szUnstamped = @((New-SzEvent 'Instance' 'UPDATE_FAILED' $szVcpu), (New-SzEvent $stack 'UPDATE_IN_PROGRESS' 'User Initiated' -NoTimestamp))
Test-SzReason @{ N = 'an event that began the operation with no Timestamp gives no line and the same failure'; Kind = 'exists'; Events = $szUnstamped; Reason = $null; Tag = '(plants vl1-old-operation, vl3-before-deploy)' }
$szNone = @((New-SzEvent 'Instance' 'UPDATE_FAILED'), (New-SzEvent $stack 'UPDATE_IN_PROGRESS' 'User Initiated'))
foreach ($case in @(
    @('a read that AWS refuses', (New-HpStep '' 'An error occurred (AccessDenied) when calling the DescribeStackEvents operation: not allowed' 254), '(no plant: the call fails, so there are no events)'),
    @('a read that finds the sign-in expired, whose message does not replace the deploy''s', (New-HpStep '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255), '(no plant: the call fails, so there are no events)'),
    @('an answer that is not JSON', (New-HpStep 'not json'), '(no plant: there are no events to read)')
  )) {
  Test-SzReason @{ N = "$($case[0]) gives no line and the same failure"; Kind = 'exists'; Step = $case[1]; Reason = $null; Tag = $case[2] }
}
Test-SzReason @{ N = 'events of the operation with no failure that has a reason gives no line and the same failure'; Kind = 'exists'; Events = $szNone; Reason = $null; Tag = '(no plant: the events hold no older operation)' }

# ---- Step 9's lines (pin P37) ---------------------------------------------------------------------------------
# $C: N, Seed (ready), Leases (a scriptblock), Foreign (the numbers of leases whose alias is a foreign file, so that
# their placement fails), ReadBack (the type the stand-in's describe-stacks answers), Want (the type the run passes,
# or empty), Expect (the place lines in order: `done:<placed>`, then `failed:<n>`, `refused:<n>` or `left:<n>`),
# Placed (the leases placed), Refused (answered unsatisfiable with no_capacity), Messages (the refusal's message byte for
# byte, by lease number, where a case gives it), Same (left as seeded, including the
# leases named by no line) and Silent (the leases that MUST NOT be named by any line). A `Full` case adds the results of a run that
# ran every step.
function Test-SzPlace($C) {
  Invoke-SzHome 'place' -Name "place: $($C.N)" -Body {
    param($h, $s)
    $stateDir = $h.StateDir
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-SzSeedRecord 'ready'))
    $seeds = @(& $C.Leases)
    Set-SzLeasesAt $h $stateDir $seeds
    $byId = @{}; foreach ($x in $seeds) { $byId[$x['id']] = $x }
    foreach ($n in @($C.Foreign)) { Write-HpFile -H $h -Path (Get-HpAliasFile $h (Get-SzAlias $n)) -Text "# a person's own file`nHost mine`n" }
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-SzAws 'exists' $C.ReadBack); rules = @(); locks = (Get-SzLocks $h $stateDir) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $lines = Get-HpLines $r.Stderr

    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $first = $C.Expect[0]
    $placed = [int]($first -replace '^done:', '')
    $outcomes = @($C.Expect | Select-Object -Skip 1 | ForEach-Object { ($_ -split ':')[0] })
    $wantShape = $startSteps + ",place done placed=$placed" + (@($outcomes | ForEach-Object { ",place $_" }) -join '') + ',run done'
    if ((Get-HpLogShape $log) -cne $wantShape) { $p.Add("The log's lines are not: $wantShape") }
    else {
      $placeLines = @($log.Lines | Where-Object { $_.Step -eq 'place' })
      for ($i = 1; $i -lt $C.Expect.Count; $i++) {
        $kind, $n = $C.Expect[$i] -split ':'
        $id = Get-SzId ([int]$n)
        $got = $placeLines[$i]
        if ($kind -eq 'failed') { if ($got.Rest -cnotmatch "^ lease=$id reason=\S.*`$") { $p.Add("Line $($i + 1) of step 9 is not place failed lease=<id> reason=<message> for lease $n") } }
        elseif ($got.Rest -cne " lease=$id") { $p.Add("Line $($i + 1) of step 9 is not place $kind lease=<id>, with no other field, for lease $n") }
      }
      foreach ($n in @($C.Silent)) { if (@($log.Lines | Where-Object { $_.Raw -like "*$(Get-SzId $n)*" }).Count -gt 0) { $p.Add("Lease $n is named by a log line, though it MUST NOT be named by any line") } }
      $deployRest = if ($C.Want) { " type=$($C.Want)" } else { '' }
      if ($log.Lines[1].Rest -cne $deployRest) { $p.Add('The deploy line does not carry the type the run passed, or carries one it did not') }
    }
    if ($lines | Where-Object { $_ -like '*could not be placed*' }) { $p.Add('A warning was printed though the call succeeded: step 9 logs a lease it did not place and does not warn') }
    foreach ($m in (Get-SzDeployProblems $calls 'exists' $C.Want $h)) { $p.Add($m) }
    Write-HpProblems "place: $($C.N): place done placed=$placed first, then $(if ($outcomes.Count -eq 0) { 'no other line' } else { ($outcomes -join ', ') + ' lines in the order the call tried the leases, refused and left with no reason field' }), exit 0" $p

    $p = New-HpProblems
    foreach ($n in @($C.Placed)) {
      $rec = Get-SzLeaseRecord $stateDir (Get-SzId $n)
      if ($null -eq $rec -or $rec['state'] -cne 'ready' -or -not $rec.ContainsKey('expires_at') -or -not $rec.ContainsKey('ssh')) { $p.Add("Lease $n is not placed ready") }
    }
    foreach ($n in @($C.Refused)) {
      $rec = Get-SzLeaseRecord $stateDir (Get-SzId $n)
      if ($null -eq $rec -or $rec['state'] -cne 'unsatisfiable') { $p.Add("Lease $n is not unsatisfiable"); continue }
      $rs = @($rec['reasons'])
      if ($rs.Count -ne 1 -or $rs[0]['code'] -cne 'no_capacity') { $p.Add("Lease $n does not hold exactly the one reason no_capacity") }
      elseif ($C.Messages -and $C.Messages.ContainsKey([string]$n) -and $rs[0]['message'] -cne $C.Messages[[string]$n]) { $p.Add("Lease $n's message is not the one the story pins, byte for byte") }
      if ($rec.ContainsKey('expires_at') -or $rec.ContainsKey('ssh') -or $rec.ContainsKey('released_at')) { $p.Add("Lease $n gained a member an unsatisfiable record does not hold") }
      foreach ($k in 'id', 'project', 'platform', 'profile', 'size', 'memory_gib', 'ttl_seconds', 'created_at', 'driver') { if ((Format-SzCanon $rec[$k]) -cne (Format-SzCanon $byId[(Get-SzId $n)][$k])) { $p.Add("Lease $n's $k changed"); break } }
    }
    foreach ($n in @($C.Same)) {
      $rec = Get-SzLeaseRecord $stateDir (Get-SzId $n)
      if ($null -eq $rec -or (Format-SzCanon $rec) -cne (Format-SzCanon $byId[(Get-SzId $n)])) { $p.Add("Lease $n's record changed: it MUST be left as it was") }
    }
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add('The host is not left ready') }
    elseif ($rec['instance_type'] -cne $C.ReadBack) { $p.Add('The record does not hold the type the stack''s read-back gave') }
    Write-HpProblems "place: $($C.N): the leases it placed are ready, the ones it refused unsatisfiable with the one reason no_capacity, the rest left as they were" $p

    if ($C.Full) {
      $p = New-HpProblems
      $wantSeq = @('aws cloudformation describe-stacks', $script:HpLookCall, 'aws cloudformation deploy', 'aws cloudformation describe-stacks', $tag) + @($dsc, $dsc, 'ssh:setup') + @($tag)
      if (((Get-HpSequence $calls) -join ',') -cne ($wantSeq -join ',')) { $p.Add("The calls are not every step of the run: the deploy, the start and the set-up's one ssh, with the call that names the host after the deploy and again after the lease was placed ($($calls.Count) calls)") }
      foreach ($call in $calls) {
        $sn = Get-HpSnapshotText $s $call['n']
        $rc = if ($sn) { Get-HpRecordFromText $sn 'agentspace' } else { $null }
        if ($sn -and ($null -eq $rc -or $rc['state'] -cne 'ready')) { $p.Add("The record is not ready at call $($call['n']): a run never takes a ready host out of ready, a resize included"); break }
      }
      $dc = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation deploy' }) | Select-Object -First 1
      if ($dc) { $rd = Get-HpRecordFromText (Get-HpSnapshotText $s $dc['n']) 'agentspace'; if ($null -eq $rd -or $rd.ContainsKey('instance_type')) { $p.Add('The record held a type while the stack''s type was changing') } }
      $lastLine = if ($lines.Count -gt 0) { $lines[-1] } else { '' }
      if ($lastLine -like '*gh in on this host once*') { $p.Add('The sign-in line was printed for a host that was already ready') }
      Write-HpProblems "resize: a resize on a ready host with no fingerprint recorded runs every step (deploy, start, the set-up, record, place) and names the host after the deploy and after the placing, its record ready at every call, with no type while the stack's changes (plants nt2-run-unnamed, nt3-deploy-unnamed)" $p
    }
  }
}

Test-SzPlace @{
  N = 'a lease that fails, one placed, two refused beside a live ready lease, and one outside SIZES named by no line'
  ReadBack = 'm9g.xlarge'; Want = ''; Foreign = @(2)
  Leases = { @((New-SzLease 1 -State 'ready' -Size 'm'), (New-SzLease 2 -Size 'm'), (New-SzLease 3 -Size 'm'), (New-SzLease 4 -Size 'l'), (New-SzLease 5 -Size 'xl'), (New-SzLease 6 -Size 'xxl')) }
  Expect = @('done:1', 'failed:2', 'refused:4', 'refused:5'); Placed = @(3); Refused = @(4, 5); Same = @(1, 2, 6); Silent = @(1, 3, 6)
}
Test-SzPlace @{
  N = 'leases the host does not meet, with no live ready lease, are left pending, and one outside SIZES is named by no line'
  ReadBack = 'm9g.xlarge'; Want = 'c9g.4xlarge'; Foreign = @()
  Leases = { @((New-SzLease 1 -Size 'l'), (New-SzLease 2 -Size 'xl'), (New-SzLease 3 -Size 'xxl')) }
  Expect = @('done:0', 'left:1', 'left:2'); Placed = @(); Refused = @(); Same = @(1, 2, 3); Silent = @(3)
}
Test-SzPlace @{
  N = 'a lease that fails and one the host does not meet, with no lease placed: failed, then left'
  ReadBack = 'm9g.xlarge'; Want = 'c9g.2xlarge'; Foreign = @(1)
  Leases = { @((New-SzLease 1 -Size 'm'), (New-SzLease 2 -Size 'l')) }
  Expect = @('done:0', 'failed:1', 'left:2'); Placed = @(); Refused = @(); Same = @(1, 2); Silent = @()
}
Test-SzPlace @{
  N = 'a resize on a ready host with no fingerprint recorded places the lease the larger type meets'
  ReadBack = 'c9g.2xlarge'; Want = 'c9g.2xlarge'; Foreign = @(); Full = $true
  Leases = { @((New-SzLease 1 -Size 'l')) }
  Expect = @('done:1'); Placed = @(1); Refused = @(); Same = @(); Silent = @()
}

# A run places only what its host meets, memory included (#0608; the story's pin P4).
function Get-SzMemoryMessage([int]$Gib) { "No capacity can be found for project 'agentspace' at size 'm' with $Gib GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory." }
Test-SzPlace @{
  N = 'beside a live ready lease on an m9g.xlarge, an m lease with 16 GiB and a plain one are placed and one with 17 is refused for its memory (plant mm1-memory-not-met)'
  ReadBack = 'm9g.xlarge'; Want = ''; Foreign = @()
  Leases = { @((New-SzLease 1 -State 'ready' -Size 'm'), (New-SzLease 2 -Size 'm' -Memory 16), (New-SzLease 3 -Size 'm' -Memory 17), (New-SzLease 4 -Size 'm')) }
  Expect = @('done:2', 'refused:3'); Placed = @(2, 4); Refused = @(3); Messages = @{ '3' = (Get-SzMemoryMessage 17) }; Same = @(1); Silent = @(1)
}
Test-SzPlace @{
  N = 'beside a live ready lease on a c9g.xlarge, an m lease with 8 GiB is placed and one with 9 refused for its memory (plant mm1-memory-not-met)'
  ReadBack = 'c9g.xlarge'; Want = ''; Foreign = @()
  Leases = { @((New-SzLease 1 -State 'ready' -Size 'm'), (New-SzLease 2 -Size 'm' -Memory 9), (New-SzLease 3 -Size 'm' -Memory 8)) }
  Expect = @('done:1', 'refused:2'); Placed = @(3); Refused = @(2); Messages = @{ '2' = (Get-SzMemoryMessage 9) }; Same = @(1); Silent = @(1)
}
Test-SzPlace @{
  N = 'a host read back with less memory than a lease asks, with no live ready lease, is never called ready for it: it is left pending (plant mm1-memory-not-met)'
  ReadBack = 'c9g.xlarge'; Want = 'm9g.xlarge'; Foreign = @()
  Leases = { @((New-SzLease 1 -Size 'm' -Memory 16)) }
  Expect = @('done:0', 'left:1'); Placed = @(); Refused = @(); Same = @(1); Silent = @()
}

# ---- A call that fails as a whole ---------------------------------------------------------------------------------
Invoke-SzHome 'place-failed' -Name 'place: a place_pending that fails as a whole' -Body {
  param($h, $s)
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-SzSeedRecord 'ready'))
  Set-SzLeasesAt $h $h.StateDir @((New-SzLease 1 -Size 'm'), (New-SzLease 2 -Size 'xl'))
  $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-SzAws 'exists' 'm9g.4xlarge'); setup = @(@{ hook = 'boot' }) }
  $job = Start-HpOperatorJob -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $reached = Wait-HpHook -S $s -Name 'boot' -Job $job
  $held = $null
  $clock = [Diagnostics.Stopwatch]::StartNew()
  try {
    if ($reached) {
      $held = Hold-HpLock -H $h -Path (Join-Path $h.StateDir 'leases.lock')
      Release-HpHook -H $h -S $s -Name 'boot'
    }
    $r = Wait-HpOperatorJob $job
  } finally { if ($held) { $held.Dispose() } }
  $clock.Stop()
  $log = Read-HpLog $h 'agentspace'
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  if (-not $reached) { $p.Add('The run never reached the set-up') }
  Add-HpRunProblems $p $r 0
  if ((Get-HpLogShape $log) -cne "$startSteps,place failed,run done") { $p.Add("The log's lines are not: $startSteps, one place failed line, run done: no refused, left or per-lease line") }
  else {
    $pf = $log.Lines | Where-Object { $_.Step -eq 'place' }
    if ($pf.Rest -notmatch '^ reason=\S.*$' -or $pf.Rest -match 'lease=') { $p.Add('The line is not place failed reason=<message> with no lease= field') }
    else {
      $reason = $pf.Rest.Substring(' reason='.Length)
      $wantReason = if ($reason.EndsWith('.')) { $reason.Substring(0, $reason.Length - 1) } else { $reason }
      # The lock is held until the run has ended, so its stop could not read the leases either, and says so last.
      if ($lines.Count -eq 0 -or $lines[-1] -cne (Get-HpNotStoppedLine $h (Get-HpLeaseLockHeld $h))) { $p.Add('The last line of stderr is not that the host was not stopped, for the held lease state lock') }
      $m = if ($lines.Count -gt 1) { [regex]::Match($lines[-2], '^agentspace: The pending leases of ''agentspace'' could not be placed: (.+); the next run places them\.$') } else { $null }
      if ($null -eq $m -or -not $m.Success) { $p.Add('The last line of the run''s own on stderr is not the warning') }
      elseif ($m.Groups[1].Value -cne $wantReason) { $p.Add('The warning''s reason is not the failure message without its prefix and its last period') }
    }
  }
  if ($clock.Elapsed.TotalSeconds -lt 25) { $p.Add('It gave up before the lease state lock''s 30 seconds') }
  $rec = Get-HpRecord $h 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_type'] -cne 'm9g.4xlarge') { $p.Add('The host is not left ready with the type the deploy recorded') }
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $h)) $leasesBefore)) { $p.Add('The lease state file changed: the leases were not left pending') }
  Write-HpProblems 'place: a call that fails as a whole gives its one place failed reason=<message>, with the warning, the host left ready, the leases pending and exit 0' $p
}

# ---- A resize (D244 B4; #0648) --------------------------------------------------------------------------------
# A `ready` host whose fingerprint is the same and whose size alone differs is given the new type and then made a
# quick start, and nothing else: no set-up, GPU setup or Tailscale. Each home makes one true full
# run, which leaves a fingerprint, and each of its cases puts the registry back as that run left it.
$rzFull = "$startSteps,place done placed=1,run done"
$rzQuick = 'run begun,quick begun,start done,record done,place done placed=1,run done'
$rzResize = 'run begun,quick resize,deploy done,quick begun,start done,record done,place done placed=1,run done'
$rzOtherGpu = "The host's GPU is not the one asked for."
$rzCapacity = 'An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity'
# The two members a quick start needs, as the registry's writer writes them, one after the other.
$rzMembers = '"full_run_at":"[^"]*","fingerprint":\{[^{}]*\}'

function Set-RzScenario($H, $S, [hashtable]$Aws) {
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $Aws; rules = @(); locks = (Get-SzLocks $H $H.StateDir) }
}
function Invoke-RzRun($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') }
function Get-RzLog($H) { Read-HpLog $H 'agentspace' }
# The first run of a home, a full one, on a host with no fingerprint: it gives the host c9g.xlarge, a plain m lease's
# type, and records what a quick start needs. Returns the registry it left.
function Invoke-RzFirstRun($H, $S) {
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-SzSeedRecord 'ready'))
  New-HpClaudeMd $H
  Set-SzLeasesAt $H $H.StateDir @((New-SzLease 1 -Size 'm'))
  Set-RzScenario $H $S (Get-SzAws 'exists' 'c9g.xlarge')
  $r = Invoke-RzRun $H $S
  $text = [IO.File]::ReadAllText((Get-HpHostsFile $H))
  if ($r.TimedOut -or $r.ExitCode -ne 0 -or [regex]::Matches($text, $rzMembers).Count -ne 1) { throw "the first run, a full one, exited $($r.ExitCode) and left no fingerprint; its log is $(Get-HpLogShape (Get-RzLog $H))" }
  $text
}
# Puts the home back as its first run left it, with these leases, and no log or note.
function Reset-RzHome($H, [string]$Registry, [object[]]$Leases) {
  Set-HpHosts $H $Registry
  Set-SzLeasesAt $H $H.StateDir $Leases
  New-HpClaudeMd $H
  Remove-HpPath -H $H -Path (Get-HpLogFile $H 'agentspace')
  Remove-HpPath -H $H -Path (Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused')
}
# A case's body, whose error is a FAIL of its own.
function Invoke-RzCase([string]$CaseName, [scriptblock]$Body) {
  try { & $Body }
  catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name "resize: $CaseName" -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}

function Add-RzShapeProblem($P, $Log, [string]$Want) {
  $got = Get-HpLogShape $Log
  if ($got -cne $Want) { $P.Add("The log's lines are not: $Want. Found: $got") }
}
# The one quick line of an outcome ends as given.
function Add-RzQuickProblem($P, $Log, [string]$Outcome, [string]$Rest) {
  $got = @($Log.Lines | Where-Object { $_.Step -ceq 'quick' -and $_.Outcome -ceq $Outcome } | ForEach-Object { $_.Rest }) -join '|'
  if ($got -cne $Rest) { $P.Add("There is not the one line quick $Outcome$Rest") }
}
function Get-RzDeploys($Calls) { @($Calls | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation deploy' }) }
# One deploy of the stack that exists, with the type as its one override.
function Add-RzDeployProblem($P, $Calls, [string]$Type) {
  $d = @(Get-RzDeploys $Calls)
  if ($d.Count -ne 1) { $P.Add("There were $($d.Count) cloudformation deploy calls, not one"); return }
  $a = @($d[0]['a'])
  $i = [Array]::IndexOf($a, '--parameter-overrides')
  if ($i -lt 0 -or (@($a | Select-Object -Skip ($i + 1)) -join ' ') -cne "InstanceType=$Type") { $P.Add("The deploy does not pass InstanceType=$Type alone") }
}
function Add-RzNoSshProblem($P, $Calls) {
  $n = @($Calls | Where-Object { $_['kind'] -cin 'ssh', 'scp' }).Count
  if ($n -gt 0) { $P.Add("$n ssh or scp calls were made") }
}
function Add-RzLeaseProblem($P, $H, [int]$N, [string]$State = 'ready') {
  $l = Get-SzLeaseRecord $H.StateDir (Get-SzId $N)
  if ($null -eq $l -or $l['state'] -cne $State) { $P.Add("Lease $N is not $State") }
}
# Neither full_run_at nor fingerprint in the record given.
function Add-RzNoMembersProblem($P, $Record, [string]$When) {
  if ($null -eq $Record) { $P.Add("There is no record $When"); return }
  $held = @('full_run_at', 'fingerprint' | Where-Object { $Record.ContainsKey($_) })
  if ($held.Count -gt 0) { $P.Add("The record holds $($held -join ' and ') $When") }
}
# Both members as they were in $Before, byte for byte, the host ready with its instance, and the new type.
function Add-RzKeptProblem($P, $H, [string]$Before, [string]$Type) {
  $after = [regex]::Match([IO.File]::ReadAllText((Get-HpHostsFile $H)), $rzMembers).Value
  if (-not $after) { $P.Add('The record does not hold full_run_at and fingerprint after the run') }
  elseif ($after -cne [regex]::Match($Before, $rzMembers).Value) { $P.Add('full_run_at and fingerprint are not the bytes they were') }
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $script:HpHostId) { $P.Add('The host is not left ready with its instance ID') }
  elseif ($rec['instance_type'] -cne $Type) { $P.Add("The record's instance_type is not $Type") }
}
# Starts the operator under the harness's environment and holds its handle, waits until the stand-in aws is at the hook
# $Hook, then ends that program and the stand-ins it started, by that handle alone. Returns whether the hook was reached.
function Stop-RzAtHook($H, $S, [string]$Hook) {
  $environment = Get-ConformanceChildEnvironment -ConformanceHome $H -Override (Get-HpEnvironment -S $S)
  $psi = [Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  foreach ($a in 'provision', '-Host', 'agentspace') { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($k in $environment.Keys) { if ($null -eq $environment[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$environment[$k] } }
  $process = [Diagnostics.Process]::Start($psi)
  try {
    $process.StandardInput.Close()
    $out = [IO.MemoryStream]::new(); $err = [IO.MemoryStream]::new()
    $null = $process.StandardOutput.BaseStream.CopyToAsync($out)
    $null = $process.StandardError.BaseStream.CopyToAsync($err)
    $flag = Join-Path $S.Dir "hook-$Hook.reached"
    $until = [DateTime]::UtcNow.AddSeconds(150)
    while (-not (Test-Path -LiteralPath $flag) -and -not $process.HasExited -and [DateTime]::UtcNow -lt $until) { Start-Sleep -Milliseconds 100 }
    $reached = (Test-Path -LiteralPath $flag) -and -not $process.HasExited
  } finally {
    # By the handle this function holds: the run it started, and that run's own stand-ins.
    if (-not $process.HasExited) { $process.Kill($true) }
    [void]$process.WaitForExit(10000)
    $process.Dispose()
  }
  $reached
}

Invoke-SzHome 'resize-linux' -Name 'resize: the resizes of a ready linux/arm64 host' -Body {
  param($h, $s)
  $registry = Invoke-RzFirstRun $h $s

  foreach ($rz in @(@{ Say = 'a resize up'; Size = 'l'; Type = 'c9g.2xlarge' }, @{ Say = 'a resize down'; Size = 's'; Type = 'c9g.large' })) {
    Invoke-RzCase $rz.Say {
      Reset-RzHome $h $registry @((New-SzLease 2 -Size $rz.Size))
      Set-RzScenario $h $s (Get-SzAws 'exists' $rz.Type)
      $r = Invoke-RzRun $h $s
      $calls = @(Get-HpCalls $s)
      $log = Get-RzLog $h

      $p = New-HpProblems
      Add-HpRunProblems $p $r 0
      Add-RzShapeProblem $p $log $rzResize
      Add-RzQuickProblem $p $log 'resize' " type=$($rz.Type)"
      Add-RzDeployProblem $p $calls $rz.Type
      Add-RzNoSshProblem $p $calls
      Add-RzLeaseProblem $p $h 2
      Write-HpProblems "resize: $($rz.Say) of a ready linux/arm64 host to $($rz.Type) after a full run logs quick resize, deploy done and the quick start's lines, makes one cloudformation deploy with that type, no ssh and no scp, and leaves the lease ready (no plant: a plant of a resize changes when one is chosen or what one keeps, not these steps)" $p

      $p = New-HpProblems
      $seen = 0; $read = -1
      for ($i = 0; $i -lt $calls.Count; $i++) { if ((Get-HpCallName $calls[$i]) -ceq 'aws cloudformation describe-stacks') { $seen++; if ($seen -eq 2) { $read = $i; break } } }
      if ($read -lt 0 -or @(Get-RzDeploys $calls).Count -ne 1) { $p.Add('The run made no one deploy with a read of the stack before and after it') }
      else {
        foreach ($call in @($calls[0..$read] | Where-Object { $_['kind'] -ceq 'aws' })) {
          $rec = Get-HpRecordFromText (Get-HpSnapshotText $s $call['n']) 'agentspace'
          if ($null -eq $rec) { $p.Add("There is no record at the call $(Get-HpCallName $call)"); break }
          $held = @('instance_type', 'full_run_at', 'fingerprint' | Where-Object { $rec.ContainsKey($_) })
          if ($held.Count -gt 0) { $p.Add("The record holds $($held -join ' and ') at the call $(Get-HpCallName $call)"); break }
        }
      }
      Write-HpProblems "resize: $($rz.Say): the record holds no instance_type, full_run_at or fingerprint at any call to AWS up to the read of the stack after its deploy, the deploy's call among them (plant rz2-kept-over-deploy)" $p

      $p = New-HpProblems
      Add-RzKeptProblem $p $h $registry $rz.Type
      Write-HpProblems "resize: $($rz.Say): after the run full_run_at and fingerprint are the bytes they were, and instance_type is $($rz.Type) (plant rz6-not-put-back)" $p

      Set-SzLeasesAt $h $h.StateDir @((New-SzLease 3 -Size $rz.Size))
      Remove-HpPath -H $h -Path (Get-HpLogFile $h 'agentspace')
      Set-RzScenario $h $s (Get-SzAws 'exists' $rz.Type)
      $r = Invoke-RzRun $h $s
      $calls = @(Get-HpCalls $s)
      $p = New-HpProblems
      Add-HpRunProblems $p $r 0
      Add-RzShapeProblem $p (Get-RzLog $h) $rzQuick
      if (@(Get-RzDeploys $calls).Count -gt 0) { $p.Add('A cloudformation deploy was made') }
      Add-RzNoSshProblem $p $calls
      Add-RzLeaseProblem $p $h 3
      Write-HpProblems "resize: the run after $($rz.Say), for another lease of the same size, is a quick start with no deploy (plant rz6-not-put-back)" $p
    }
  }

  # A run cut off in step 4: at the existence check, the step's first call, where only the run's own removal (step 4.2)
  # has been made, and while the stack is deployed.
  foreach ($cut in @(
      @{ Say = 'at the existence check of its deploy step'; Key = 'cloudformation describe-stacks'; Tag = 'plant rz2-kept-over-deploy' },
      @{ Say = 'while cloudformation deploy runs'; Key = 'cloudformation deploy'; Tag = 'plant rz2-kept-over-deploy' })) {
    Invoke-RzCase "a run cut off $($cut.Say)" {
      Reset-RzHome $h $registry @((New-SzLease 2 -Size 'l'))
      $aws = Get-SzAws 'exists' 'c9g.2xlarge'
      # Get-SzAws gives a single answer by itself and not in an array.
      @($aws[$cut.Key])[0]['hook'] = 'cut'
      Set-RzScenario $h $s $aws
      $p = New-HpProblems
      if (-not (Stop-RzAtHook $h $s 'cut')) { $p.Add("The run did not get to the call where it was to be cut off; its log is $(Get-HpLogShape (Get-RzLog $h))") }
      else {
        Add-RzNoMembersProblem $p (Get-HpRecord $h 'agentspace') 'after the run was cut off'
        Remove-HpPath -H $h -Path (Get-HpLogFile $h 'agentspace')
        Set-RzScenario $h $s (Get-SzAws 'exists' 'c9g.2xlarge')
        $r = Invoke-RzRun $h $s
        Add-HpRunProblems $p $r 0
        Add-RzShapeProblem $p (Get-RzLog $h) $rzFull
        Add-RzLeaseProblem $p $h 2
      }
      Write-HpProblems "resize: a run cut off $($cut.Say) leaves the record with neither full_run_at nor fingerprint, and the next run is a full one, with the set-up ($($cut.Tag))" $p
    }
  }

  Invoke-RzCase 'a resize whose deploy fails' {
    Reset-RzHome $h $registry @((New-SzLease 2 -Size 'l'))
    $aws = Get-SzAws 'exists' 'c9g.2xlarge' @{ 'cloudformation deploy' = @((New-HpStep '' '' 255)) }
    Set-RzScenario $h $s $aws
    $r = Invoke-RzRun $h $s
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $deployFailed") { $p.Add('The last line of stderr is not the deploy''s failure message') }
    Add-RzShapeProblem $p (Get-RzLog $h) 'run begun,quick resize,deploy failed'
    $rec = Get-HpRecord $h 'agentspace'
    Add-RzNoMembersProblem $p $rec 'after the failed deploy'
    if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add('The host is not left ready') }
    Add-RzLeaseProblem $p $h 2 'pending'
    Remove-HpPath -H $h -Path (Get-HpLogFile $h 'agentspace')
    Set-RzScenario $h $s (Get-SzAws 'exists' 'c9g.2xlarge')
    $r = Invoke-RzRun $h $s
    Add-HpRunProblems $p $r 0
    Add-RzShapeProblem $p (Get-RzLog $h) $rzFull
    Add-RzLeaseProblem $p $h 2
    Write-HpProblems "resize: a resize whose deploy fails ends as a failed deploy, with neither full_run_at nor fingerprint, and the next run is a full one (no plant: a failed deploy ends the run before anything is put back, and deploy removes both members itself)" $p
  }

  Invoke-RzCase 'a resize with a stale fingerprint' {
    Reset-RzHome $h $registry @((New-SzLease 2 -Size 'l'))
    Write-HpFile -H $h -Path (Join-Path $h.UserProfile '.claude\CLAUDE.md') -Text "Another made-up instruction file.`n"
    Set-RzScenario $h $s (Get-SzAws 'exists' 'c9g.2xlarge')
    $r = Invoke-RzRun $h $s
    $log = Get-RzLog $h
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-RzShapeProblem $p $log "run begun,quick skipped,deploy done,start done,$script:HpSetupShape,record done,place done placed=1,run done"
    Add-RzQuickProblem $p $log 'skipped' ' reason=CLAUDE.md differs.'
    Add-RzLeaseProblem $p $h 2
    Write-HpProblems "resize: a size that differs on a host whose CLAUDE.md changed since its full run is no resize: quick skipped reason=CLAUDE.md differs. and a full run (plant rz3-stale-trusted)" $p
  }

  Invoke-RzCase 'a resize whose deploy leaves another instance' {
    Reset-RzHome $h $registry @((New-SzLease 2 -Size 'l'))
    # The existence check reads the stack, and the read after the deploy names another instance.
    $aws = Get-SzAws 'exists' 'c9g.2xlarge' @{ 'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_COMPLETE' $script:HpHostId 'c9g.xlarge'), (New-HpStack $stack 'UPDATE_COMPLETE' $script:HpIdA 'c9g.2xlarge')); 'ec2 describe-instances' = @((New-HpDescribe -Id $script:HpIdA -Type 'c9g.2xlarge')) }
    Set-RzScenario $h $s $aws
    $r = Invoke-RzRun $h $s
    $calls = @(Get-HpCalls $s)
    $log = Get-RzLog $h
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-RzShapeProblem $p $log "run begun,quick resize,deploy done,quick failed,start done,$script:HpSetupShape,record done,place done placed=1,run done"
    Add-RzQuickProblem $p $log 'failed' ' reason=The deploy left another instance or another type.'
    Add-RzDeployProblem $p $calls 'c9g.2xlarge'
    $first = @($calls | Where-Object { $_['kind'] -ceq 'ssh' })[0]
    if ($null -eq $first) { $p.Add('No ssh call was made') }
    else { Add-RzNoMembersProblem $p (Get-HpRecordFromText (Get-HpSnapshotText $s $first['n']) 'agentspace') 'at the full run''s first ssh call' }
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $script:HpIdA) { $p.Add('The host is not left ready with the instance the deploy left') }
    Add-RzLeaseProblem $p $h 2
    Write-HpProblems "resize: a deploy that leaves another instance is logged quick failed reason=The deploy left another instance or another type. after deploy done, and the run goes on in full on that instance, with one deploy and neither full_run_at nor fingerprint until it has set the host up (plant rz4-other-instance)" $p
  }

  Invoke-RzCase 'a resize whose start AWS has no host free for' {
    Reset-RzHome $h $registry @((New-SzLease 2 -Size 'l'))
    $stopped = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ InstanceId = $script:HpHostId; State = @{ Name = 'stopped' }; LaunchTime = '2020-01-01T00:00:00+00:00'; InstanceType = 'c9g.2xlarge'; Placement = @{ AvailabilityZone = 'us-east-2a' } }) }) })
    $aws = Get-SzAws 'exists' 'c9g.2xlarge' @{ 'ec2 describe-instances' = @($stopped); 'ec2 start-instances' = @((New-HpStep '' $rzCapacity 254)) }
    Set-RzScenario $h $s $aws
    $r = Invoke-RzRun $h $s
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $rzCapacity") { $p.Add('The last line of stderr is not AWS''s own text') }
    Add-RzShapeProblem $p (Get-RzLog $h) 'run begun,quick resize,deploy done,quick begun,start full,quick failed'
    $note = Join-Path (Get-HpHostFolder $h 'agentspace') 'run-refused'
    $said = if (Test-Path -LiteralPath $note -PathType Leaf) { [IO.File]::ReadAllText($note) } else { '' }
    if ($said -cnotmatch ('\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + [regex]::Escape("This host's setup failed: no-capacity c9g.2xlarge us-east-2a.") + "`n\z")) { $p.Add('The run''s note does not say no-capacity, the type and the zone') }
    Add-RzKeptProblem $p $h $registry 'c9g.2xlarge'
    Add-RzLeaseProblem $p $h 2 'pending'
    Write-HpProblems "resize: a start that AWS has no host free for after the resize ends the run no-capacity, with full_run_at and fingerprint there as they were and the new instance_type (plant rz6-not-put-back)" $p

    Remove-HpPath -H $h -Path (Get-HpLogFile $h 'agentspace')
    Set-RzScenario $h $s (Get-SzAws 'exists' 'c9g.2xlarge')
    $r = Invoke-RzRun $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-RzShapeProblem $p (Get-RzLog $h) $rzQuick
    if (@(Get-RzDeploys $calls).Count -gt 0) { $p.Add('A cloudformation deploy was made') }
    Add-RzLeaseProblem $p $h 2
    Write-HpProblems "resize: the run after a resize that found no host free is a quick start (plant rz6-not-put-back)" $p
  }
}

# ---- A resize on windows/amd64 ---------------------------------------------------------------------------------
# A plain size for another plain size is a resize, and so is a GPU size for another of the same GPU, whose driver is
# asked after once. A GPU that comes or goes makes a full run. The GPU setup's scenario, home and log are
# gpu-setup-common.ps1's, whose functions read $stack: each body sets it to the Windows host's.
function New-RzWinLease([int]$N, [string]$Size, [string]$Gpu = '') {
  $r = [ordered]@{ id = (Get-SzId $N); project = 'agentspace'; state = 'pending'; platform = 'windows/amd64'; profile = 'agent-windows'; size = $Size }
  if ($Gpu) { $r['gpu'] = $Gpu }
  $r['ttl_seconds'] = 3600
  $r['created_at'] = '2026-11-21T00:00:00Z'
  $r['driver'] = 'ec2'
  $r
}
# Whether a full run on a host of $Type sends the GPU setup's ahead command (#0650): only on one with a GPU.
function Get-RzAhead([string]$Type) { if ($Type -clike 'g6*') { 'sent' } else { 'none' } }
# The first run of a Windows home, a full one, on a host of $Type with no fingerprint and no lease. Returns the
# registry it left.
function Invoke-RzWinFirstRun($H, $S, [string]$Type) {
  Initialize-GsHome $H -Type $Type
  Set-GsScenario $H $S -Type $Type -Ahead (Get-RzAhead $Type)
  $r = Invoke-GsProvision $H $S
  $text = [IO.File]::ReadAllText((Get-HpHostsFile $H))
  if ($r.TimedOut -or $r.ExitCode -ne 0 -or [regex]::Matches($text, $rzMembers).Count -ne 1) { throw "the first run, a full one, exited $($r.ExitCode) and left no fingerprint; its log is $(Get-HpLogShape (Get-GsLog $H))" }
  $text
}
function Reset-RzWinHome($H, [string]$Registry, [object[]]$Leases) {
  Set-HpHosts $H $Registry
  Set-HpLeases $H $Leases
  New-HpClaudeMd $H
  Remove-HpPath -H $H -Path (Get-HpLogFile $H 'agentspace.windows-amd64')
  Remove-HpPath -H $H -Path (Get-GsNotePath $H)
}
# A resize on a Windows host: the steps, the one deploy, no ssh or scp, the GPU sends given and no Tailscale step, and
# then what the record keeps. $C: Say, Size, Gpu (of the lease), Type (decided), Asked (the GPU sends).
function Test-RzWinResize($H, $S, [string]$Registry, $C) {
  Reset-RzWinHome $H $Registry @((New-RzWinLease 2 $C.Size $C.Gpu))
  Set-GsScenario $H $S -Type $C.Type -Ahead 'none'
  $r = Invoke-GsProvision $H $S
  $calls = @(Get-HpCalls $S)
  $log = Get-GsLog $H

  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-GsAheadProblems $p $calls 'none'
  Add-RzShapeProblem $p $log $rzResize
  Add-RzQuickProblem $p $log 'resize' " type=$($C.Type)"
  Add-RzDeployProblem $p $calls $C.Type
  Add-RzNoSshProblem $p $calls
  Add-GsAskedProblem $p $S $C.Asked
  if (@(Get-HpTailscaleAsked $S).Count -gt 0) { $p.Add('A call of the Tailscale step was made') }
  Add-RzLeaseProblem $p $H 2
  Write-HpProblems "resize: windows/amd64: $($C.Say) is a resize to $($C.Type): one deploy and the quick start, no ssh, scp or Tailscale step, $(if ($C.Asked) { 'the driver''s check asked once and no setup' } else { 'no command of the GPU setup' }) (no plant: a plant of a resize changes when one is chosen or what one keeps, not these steps)" $p

  $p = New-HpProblems
  $after = [regex]::Match([IO.File]::ReadAllText((Get-HpHostsFile $H)), $rzMembers).Value
  if (-not $after -or $after -cne [regex]::Match($Registry, $rzMembers).Value) { $p.Add('full_run_at and fingerprint are not there as they were') }
  $rec = Get-GsRecord $H
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_type'] -cne $C.Type) { $p.Add("The host is not left ready at $($C.Type)") }
  Write-HpProblems "resize: windows/amd64: $($C.Say): after the run full_run_at and fingerprint are the bytes they were, and instance_type is $($C.Type) (plant rz6-not-put-back)" $p
}
# A GPU that comes or goes: a full run, said by its quick skipped line. $C: Say, Size, Gpu, Type, Shape, Asked.
function Test-RzWinFull($H, $S, [string]$Registry, $C) {
  Reset-RzWinHome $H $Registry @((New-RzWinLease 2 $C.Size $C.Gpu))
  Set-GsScenario $H $S -Type $C.Type -Ahead (Get-RzAhead $C.Type)
  $r = Invoke-GsProvision $H $S
  $calls = @(Get-HpCalls $S)
  $log = Get-GsLog $H
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  # The host was ready, so one that gets a GPU is only fetched for.
  Add-GsAheadProblems $p $calls $(if ($C.Asked) { 'fetch' } else { 'none' })
  Add-RzShapeProblem $p $log $C.Shape
  Add-RzQuickProblem $p $log 'skipped' " reason=$rzOtherGpu"
  Add-RzDeployProblem $p $calls $C.Type
  Add-GsAskedProblem $p $S $C.Asked
  Add-RzLeaseProblem $p $H 2
  Write-HpProblems "resize: windows/amd64: $($C.Say) is no resize: quick skipped reason=$rzOtherGpu and a full run, $(if ($C.Asked) { 'with the GPU''s setup' } else { 'with no command of the GPU setup' }) (plant rz1-gpu-comes-quick)" $p
}

Invoke-SzHome 'resize-windows' -Name 'resize: windows/amd64: a host with no GPU that changes its size' -Body {
  param($h, $s)
  $stack = $winStack
  $registry = Invoke-RzWinFirstRun $h $s 'm8a.4xlarge'
  Invoke-RzCase 'windows/amd64: a plain size for another plain size' {
    Test-RzWinResize $h $s $registry @{ Say = 'a plain size for another plain size'; Size = '2xl'; Gpu = ''; Type = 'c8a.8xlarge'; Asked = '' }
  }
  Invoke-RzCase 'windows/amd64: a GPU that comes' {
    Test-RzWinFull $h $s $registry @{ Say = 'a GPU that comes'; Size = 'xl'; Gpu = 'l4'; Type = 'g6.4xlarge'; Asked = $fullAsked
      Shape = "run begun,quick skipped,deploy done,start done,gpu ahead,$script:HpWindowsSetupShape,gpu begun,gpu ahead,gpu done,tailscale begun,tailscale installed,tailscale skipped,record done,place done placed=1,run done" }
  }
}

Invoke-SzHome 'resize-windows-gpu' -Name 'resize: windows/amd64: a host with a GPU that changes its size' -Body {
  param($h, $s)
  $stack = $winStack
  $registry = Invoke-RzWinFirstRun $h $s 'g6.4xlarge'
  Invoke-RzCase 'windows/amd64: a GPU that goes' {
    Test-RzWinFull $h $s $registry @{ Say = 'a GPU that goes'; Size = 'xl'; Gpu = ''; Type = 'm8a.4xlarge'; Asked = ''
      Shape = "run begun,quick skipped,deploy done,start done,$script:HpWindowsSetupShape,record done,place done placed=1,run done" }
  }
  Invoke-RzCase 'windows/amd64: a GPU size for another of the same GPU' {
    Test-RzWinResize $h $s $registry @{ Say = 'a GPU size for another of the same GPU'; Size = '2xl'; Gpu = 'l4'; Type = 'g6.8xlarge'; Asked = 'driver check' }
  }
}

Exit-ConformanceRun
