#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of how the operator names a host in the EC2 console (E1.15-T02-S14, #0585; D210 Y1, Y2, Y4), run through the test
# seam (docs/operator.md, "The host's name in the EC2 console" and "The test seam"). From v1.15 a deploy that succeeded, a person's or a
# provisioning run's, makes one `aws ec2 create-tags` call once the instance is recorded, and a run whose placing step made a lease
# ready makes one after it. A call that fails is one warning and, in a run, one log line, and fails nothing.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) and the stand-ins of
# host-provision-common.ps1, runs one `deploy` or `provision`, and reads the calls the stand-ins logged, in order, with stderr, the exit
# code and the run's log. What the call, the warning and the log line MUST be comes from ..\console-name-common.ps1 alone, and no name
# is written in this file. The stand-in answers the call with nothing and exit 0 unless the case says otherwise, so no case shows that
# AWS sets the tags.
#
# Plants. Each case names plants it certainly fails on, and not every one (docs/conformance.md, "v1.15-T02-S14's cases and plants"):
# - nt2-run-unnamed: a provisioning run that made a lease ready makes no call for it.
# - nt3-deploy-unnamed: a deploy that succeeded makes no call.
# - nt4-always-first: the number is always 001.
# - nt5-arch-before-system: the name has the architecture before the system.
# - nt6-unlisted-named: a host with no number is named host-001.
# - nt7-tag-missing: the call has no tag `agentspace`.
# - nt9-failure-fails-run: a call that fails, fails the run.
# - nt13-region-default: the call goes to us-east-2 whatever the host's record says.
# - nt14-id-in-warning: the warning holds the instance ID.
#
# The cases, by -Case: updated, created, second, unlisted, region, refused, expired (a person's deploy); placed, none, quick, run-refused
# (a provisioning run). A host whose record is gone when a run names it is test-unmet-host-provision-success.ps1's.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every program under test reaches only the stand-ins. Every write is at a path the harness's assert
# checked. A failure reason never quotes a program's output but through the suite's mask, and the instance IDs are made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-host-name-tags.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')

$ErrorActionPreference = 'Stop'
$nm = 'operator.md#the-hosts-name-in-the-ec2-console'
$hostId = $script:HpHostId
$tagCall = 'aws ec2 create-tags'
$firstLease = '11111111-1111-4111-8111-111111111111'
$secondLease = '22222222-2222-4222-8222-222222222222'
$startSteps = 'run begun,deploy done,start done,sync done,bootstrap done,resync done,record done'
# What AWS says of a call it refuses, which names an instance and an account, and what the AWS CLI says of an expired sign-in.
$refusal = "An error occurred (UnauthorizedOperation) when calling the CreateTags operation: User arn:aws:iam::$('1111' + '2222' + '3333'):user/stand-in is not authorized to tag instance/$hostId"
$expiry = 'Your session has expired. Please reauthenticate using ''aws login''.'
function Get-Selected([string]$Name) { $Name -like $Case }

# ---- The homes ---------------------------------------------------------------------------------------------------------
# The project's record on $Platform. -Region is written where state.md puts it, before `stack`.
function New-HnRecord([string]$Platform = 'linux/arm64', [string]$State = 'ready', [string]$Region = '') {
  $rec = New-PfRecord -Project 'agentspace' -Platform $Platform -State $State -InstanceId $(if ($State -ceq 'ready') { $hostId } else { '' })
  if ($Region) { $rec = $rec.Replace(',"stack":', ',"region":"' + $Region + '","stack":') }
  $rec
}
# The project list with the project's entry, whose platforms are those given, in their order, or none, which is linux/arm64 alone.
function New-HnList([string[]]$Platforms = @()) {
  $list = @($Platforms | ForEach-Object { '{"platform":"' + $_ + '","approved":"2026-11-20"}' }) -join ','
  '{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20"' + $(if ($list) { ',"platforms":[' + $list + ']' } else { '' }) + '}]}' + "`n"
}
# The answers of the AWS CLI for the project's host on $Platform, whose stack is there with -Exists and is created without, and the
# steps that answer the naming call, when the case gives any.
function Set-HnScenario($H, $S, [string]$Platform = 'linux/arm64', [switch]$Exists, [object[]]$Naming = @()) {
  $stack = Get-PfStack 'agentspace' $Platform
  $type = if ($Platform -ceq 'linux/arm64') { 'm9g.xlarge' } else { 'm8a.xlarge' }
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists:$Exists
  $aws['cloudformation describe-stacks'] = if ($Exists) { @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId $type)) } else { @((New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $hostId $type)) }
  if ($Naming.Count -gt 0) { $aws['ec2 create-tags'] = $Naming }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @((Get-HpBootstrapRule)); locks = @{ leases = (Join-Path $H.StateDir 'leases.lock') } }
}
# A home whose registry holds swimcoach's record and the one given, with the project list given, or none for $List empty, and what a sync copies,
# so that nothing is said on stderr but what a case looks for.
function Initialize-HnHome($H, [string]$Record, [string]$List) {
  if ($List) { Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($Record)) -ProjectsText $List }
  else { Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($Record)) -NoProjects }
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
}

# ---- What a case compares ----------------------------------------------------------------------------------------------
function Get-HnTagCalls($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq $tagCall }) }
# Each naming call has exactly the arguments the spec gives, in order, each whole, and there are $Count of them.
function Add-HnCallProblems($P, $Calls, [int]$Count, [string]$Platform = 'linux/arm64', [int]$Number = 1, [string]$Region = 'us-east-2') {
  $tags = @(Get-HnTagCalls $Calls)
  if ($tags.Count -ne $Count) { $P.Add("ec2 create-tags was called $($tags.Count) time(s), not $Count") }
  $want = Get-CnCallArguments -InstanceId $hostId -Project 'agentspace' -Platform $Platform -Number $Number -Region $Region
  foreach ($c in $tags) {
    $got = @($c['a'])
    if ($got.Count -ne $want.Count) { $P.Add("The naming call has $($got.Count) arguments, not $($want.Count)"); continue }
    for ($i = 0; $i -lt $want.Count; $i++) { if ([string]$got[$i] -cne $want[$i]) { $P.Add("Argument $($i + 1) of the naming call is not '$($want[$i])': it is '$($got[$i])'") } }
  }
}
# The deploy's own calls come first, and the naming call right after the read of the stack that gives the instance.
function Add-HnPlaceProblems($P, $Calls, [switch]$Create) {
  $want = @('aws cloudformation describe-stacks') + $(if ($Create) { @('aws ssm get-parameter') } else { @() }) + @('aws cloudformation deploy', 'aws cloudformation describe-stacks', $tagCall)
  $got = @(Get-HpSequence $Calls | Select-Object -First $want.Count)
  if (($got -join ',') -cne ($want -join ',')) { $P.Add("The first calls are not $($want -join ', '): they are $($got -join ', ')") }
}
# `cloudformation deploy` has the one tag it always had, project=<stack>, and nothing of the two.
function Add-HnDeployArgumentProblems($P, $Calls, [string]$Platform = 'linux/arm64') {
  $deploys = @($Calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq 'aws cloudformation deploy' })
  if ($deploys.Count -ne 1) { $P.Add("cloudformation deploy was called $($deploys.Count) time(s), not once"); return }
  $a = @($deploys[0]['a'] | ForEach-Object { [string]$_ })
  $at = [Array]::IndexOf($a, '--tags')
  if ($at -lt 0 -or $at + 1 -ge $a.Count -or $a[$at + 1] -cne "project=$(Get-PfStack 'agentspace' $Platform)") { $P.Add('cloudformation deploy has no --tags project=<stack>') }
  elseif ($at + 2 -lt $a.Count -and $a[$at + 2] -cne '--parameter-overrides') { $P.Add('cloudformation deploy has a tag more than project=<stack>') }
  if (@($a | Where-Object { $_.Contains('Key=') -or $_.Contains('agentspace - ') }).Count -gt 0) { $P.Add('cloudformation deploy holds something of the host''s name') }
}
# Stderr says that the host was not named exactly $Count times, each the one line for $Why, and holds nothing of what AWS said.
function Add-HnWarningProblems($P, $Run, [int]$Count, [string]$Why = '') {
  $said = @(Get-HpLines $Run.Stderr | Where-Object { $_.Contains('EC2 console') })
  if ($said.Count -ne $Count) { $P.Add("Stderr says $($said.Count) time(s) that the host could not be named, not $Count") }
  if ($Why) {
    $want = Get-CnOperatorWarning -HostName 'agentspace' -Why $Why
    foreach ($line in $said) { if ($line -cne $want) { $P.Add('A warning is not, byte for byte, the one the spec gives'); break } }
    if ($said | Where-Object { $_.Contains($hostId) }) { $P.Add('A warning holds the instance ID') }
  }
  if ($Run.Stderr.Contains('CreateTags') -or $Run.Stderr.Contains('Please reauthenticate')) { $P.Add('Stderr holds what the call answered') }
}
function Get-HnShapeProblem($Log, [string]$Want) { if ((Get-HpLogShape $Log) -cne $Want) { "The log's lines are not: $Want (they are: $(Get-HpLogShape $Log))" } }

# ---- A person's deploy -------------------------------------------------------------------------------------------------
$deployForms = @(
  @{ Key = 'updated'; Say = 'a deploy of a host whose stack is there names it once, after the stack is read and before the sync, with the number 001, says nothing of it, and gives cloudformation deploy no tag of the two'
    Platform = 'linux/arm64'; State = 'ready'; List = (New-HnList); Number = 1; Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'created'; Say = 'a deploy that makes the host''s stack names the new instance once, after the stack is read and before the sync, with the number 001, and gives cloudformation deploy no tag of the two'
    Platform = 'linux/arm64'; State = 'creating'; List = (New-HnList); Number = 1; Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'second'; Say = 'a deploy of a linux/amd64 host whose project''s entry names that platform second names it with the number 002'
    Platform = 'linux/amd64'; State = 'ready'; List = (New-HnList @('linux/arm64', 'linux/amd64')); Number = 2; Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt4-always-first, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'unlisted'; Say = 'a deploy of a host with no project list sets the tag agentspace alone, and names no Name'
    Platform = 'linux/arm64'; State = 'ready'; List = ''; Number = 0; Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt6-unlisted-named, nt7-tag-missing' }
  @{ Key = 'region'; Say = 'a deploy of a host whose record says us-east-1, with us-east-2 the current region, names it in us-east-1'
    Platform = 'linux/arm64'; State = 'ready'; List = (New-HnList); Number = 1; Region = 'us-east-1'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, nt13-region-default' }
)
foreach ($f in $deployForms) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${nm}: $($f.Say) (D210 Y1, Y2, Y4; $($f.Plants))"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $region = if ($f.Region -ceq 'us-east-2') { '' } else { $f.Region }
    $exists = $f.State -ceq 'ready'
    Initialize-HnHome $h (New-HnRecord -Platform $f.Platform -State $f.State -Region $region) $f.List
    Set-HnScenario $h $s -Platform $f.Platform -Exists:$exists
    $arguments = @('deploy', '-Host', 'agentspace')
    if ($f.Platform -cne 'linux/arm64') { $arguments += @('-Platform', $f.Platform) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments $arguments
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 1 $f.Platform $f.Number $f.Region
    Add-HnPlaceProblems $p $calls -Create:(-not $exists)
    Add-HnDeployArgumentProblems $p $calls $f.Platform
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}

$failForms = @(
  @{ Key = 'refused'; Say = 'AWS refuses'; Why = 'refused'; Text = $refusal; Code = 254 }
  @{ Key = 'expired'; Say = 'fails for an expired sign-in'; Why = 'expired'; Text = $expiry; Code = 255 }
)
foreach ($f in $failForms) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${nm}: a deploy whose naming call $($f.Say) goes on as one whose call works: exit 0, the same calls in the same order, the same registry, and one warning that says why, with no ID (D210 Y4; plants nt3-deploy-unnamed, nt14-id-in-warning)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    $seen = @(foreach ($naming in @(), @((New-HpStep '' "$($f.Text)`n" $f.Code))) {
        Initialize-HnHome $h (New-HnRecord) (New-HnList)
        Set-HnScenario $h $s -Exists -Naming $naming
        $r = Invoke-HpOperator -H $h -S $s -Arguments @('deploy', '-Host', 'agentspace')
        [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $s); Hosts = (Get-HpFileBytes (Get-HpHostsFile $h)) }
      })
    $sound = $seen[0]; $failed = $seen[1]
    Add-HpRunProblems $p $sound.Run 0
    Add-HnWarningProblems $p $sound.Run 0
    Add-HpRunProblems $p $failed.Run 0
    Add-HnCallProblems $p $failed.Calls 1
    Add-HnWarningProblems $p $failed.Run 1 $f.Why
    if (((Get-HpSequence $failed.Calls) -join ',') -cne ((Get-HpSequence $sound.Calls) -join ',')) { $p.Add('The calls are not those of the deploy whose naming call works') }
    if (-not (Test-HpSameBytes $failed.Hosts $sound.Hosts)) { $p.Add('The registry is not what the deploy whose naming call works leaves') }
    Write-HpProblems $name $p
  }
}

# ---- A provisioning run ------------------------------------------------------------------------------------------------
function Invoke-HnProvision($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') }
function Add-HnPlacedProblems($P, $H, [string]$Id) {
  $rec = @(Read-HpLeases $H | Where-Object { $_['id'] -ceq $Id }) | Select-Object -First 1
  if ($null -eq $rec -or $rec['state'] -cne 'ready') { $P.Add('The lease was not made ready') }
}

if (Get-Selected 'placed') {
  $name = "${nm}: a provisioning run that makes a lease ready names the host twice, after its deploy and as its last call of all, with the lease state lock free, and logs and says nothing of either (D210 Y4; plants nt2-run-unnamed, nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HpLeases $h @((New-HpLeaseRecord -Id $firstLease))
    Set-HnScenario $h $s -Exists
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 2
    Add-HnPlaceProblems $p $calls
    Add-HnDeployArgumentProblems $p $calls
    if ($calls.Count -eq 0 -or (Get-HpCallName $calls[-1]) -cne $tagCall) { $p.Add('The run''s last call is not the one that names the host') }
    elseif ($calls[-1]['locks']['leases'] -ne $false) { $p.Add('The lease state lock was held, or was never made, when the last call named the host') }
    $shape = Get-HnShapeProblem (Read-HpLog $h 'agentspace') "$startSteps,place done placed=1,run done"
    if ($shape) { $p.Add($shape) }
    Add-HnPlacedProblems $p $h $firstLease
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'none') {
  $name = "${nm}: a provisioning run with no lease to place names the host once, after its deploy, and not again (D210 Y4; plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HnScenario $h $s -Exists
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 1
    Add-HnPlaceProblems $p $calls
    $shape = Get-HnShapeProblem (Read-HpLog $h 'agentspace') "$startSteps,place done placed=0,run done"
    if ($shape) { $p.Add($shape) }
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'quick') {
  $name = "${nm}: a quick start that makes a lease ready, which deploys nothing, names the host once, as its last call of all (D210 Y4; plants nt2-run-unnamed, nt5-arch-before-system, nt7-tag-missing)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    # A first run, a full one, records full_run_at and the fingerprint, so that the next run is a quick start.
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HpLeases $h @((New-HpLeaseRecord -Id $firstLease))
    Set-HnScenario $h $s -Exists
    $first = Invoke-HnProvision $h $s
    if ($first.TimedOut -or $first.ExitCode -ne 0 -or ([IO.File]::ReadAllText((Get-HpHostsFile $h))) -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $p.Add('The first run, a full run, did not leave what a quick start needs') }
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    Set-HpLeases $h @((New-HpLeaseRecord -Id $secondLease))
    Set-HnScenario $h $s -Exists
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 1
    if ($calls.Count -eq 0 -or (Get-HpCallName $calls[-1]) -cne $tagCall) { $p.Add('The run''s last call is not the one that names the host') }
    $second = [pscustomobject]@{ Lines = @((Read-HpLog $h 'agentspace').Lines | Select-Object -Skip $before) }
    $shape = Get-HnShapeProblem $second 'run begun,quick begun,start done,record done,place done placed=1,run done'
    if ($shape) { $p.Add($shape) }
    Add-HnPlacedProblems $p $h $secondLease
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'run-refused') {
  $name = "${nm}: a provisioning run whose naming calls AWS refuses succeeds all the same: exit 0, the lease ready, last_success_at written and no note left, and for each call one log line, name failed reason=<why>, in its place, and one warning, with no ID (D210 Y4; plants nt2-run-unnamed, nt3-deploy-unnamed, nt9-failure-fails-run, nt14-id-in-warning)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HpLeases $h @((New-HpLeaseRecord -Id $firstLease))
    Set-HnScenario $h $s -Exists -Naming @((New-HpStep '' "$refusal`n" 254))
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace'
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 2
    Add-HnWarningProblems $p $r 2 'refused'
    $want = 'run begun,deploy done,name failed,start done,sync done,bootstrap done,resync done,record done,place done placed=1,name failed,run done'
    $shape = Get-HnShapeProblem $log $want
    if ($shape) { $p.Add($shape) }
    $line = Get-CnLogLine -Why 'refused'
    foreach ($l in @($log.Lines | Where-Object { $_.Step -ceq 'name' })) { if ("$($l.Step) $($l.Outcome)$($l.Rest)" -cne $line) { $p.Add("A line of the host that was not named is not: $line"); break } }
    Add-HnPlacedProblems $p $h $firstLease
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'ready' -or -not $rec.ContainsKey('last_success_at')) { $p.Add('The host is not recorded ready with the run''s success') }
    if (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $h 'agentspace') 'run-refused')) { $p.Add('The run left a note that the host''s setup failed') }
    Write-HpProblems $name $p
  }
}
Exit-ConformanceRun
