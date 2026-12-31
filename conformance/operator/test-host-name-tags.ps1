#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of how the operator names a host in the EC2 console (E1.15-T02-S14, #0585; D210 Y1, Y2, Y4; E1.15-T02-S15, #0586;
# D210 Y9; E1.20-T00a-S03, #0664; D248), run through the test seam (docs/operator.md, "The host's name in the EC2 console" and "The test seam"). From v1.15 a deploy that succeeded, a person's or a
# provisioning run's, makes one `aws ec2 create-tags` call once the instance is recorded, and a run whose placing step made a lease
# ready makes one after it. A call that fails is one warning and, in a run, one log line, and fails nothing. What the host is for is
# the label of the newest live `ready` lease on it that has one, after the hostname, or just the hostname without a label. From #0664 the name says for whom the
# host is: the `for` of the newest live `ready` lease on it that has one, and with none its own project; `for` and `label` are each
# picked on their own. With no live `ready` lease on the host at all, the newest live `pending` one's are used, by the same rules,
# which replaces D210 Y9's "a pending lease's label MUST NOT be used". A lease state file that cannot be read, or is not valid,
# leaves the `Name` as it is.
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
# - nt4-always-first: host-001 replaces the hostname when there is no label.
# - nt5-arch-before-system: the name has the architecture before the system.
# - nt6-unlisted-named: a host with no list entry loses the Name tag.
# - nt7-tag-missing: the call has no tag `agentspace`.
# - nt9-failure-fails-run: a call that fails, fails the run.
# - nt13-region-default: the call goes to us-east-2 whatever the host's record says.
# - nt14-id-in-warning: the warning holds the instance ID.
# And of labels (docs/conformance.md, "v1.15-T02-S15's cases and plants"):
# - lb10-oldest-label: the oldest live `ready` lease's label names the host.
# - lb11-pending-label, lb12-expired-label, lb13-released-label: the label of a lease in that state is used.
# - lb14-other-platform-label, lb15-other-project-label: the label of a lease on another host is used.
# - lb16-number-over-label: the label is dropped.
# - lb17-number-though-unreadable: the hostname is written though the lease state file cannot be read or is not valid.
# - lb18-reads-under-the-lock: the leases are read under the lease state lock, waited for up to 30 seconds, and read all the same after.
# And of for (docs/conformance.md, "E1.20-T00a-S03's cases and plants"):
# - fr4-name-ignores-for: the name says the host's own project though there is a for.
# - fr5-oldest-for: the oldest live `ready` lease's for is used.
# - fr6-for-with-the-label: for is taken only from the lease that gave the label.
# - fr7-pending-for, fr8-expired-for, fr9-released-for: the for of a lease in that state is used.
# - fr13-other-platform-for, fr14-other-project-for: the for of a lease on another host is used.
# - fr2-not-in-record: the record that is written back has no for.
# And of a pending lease (D248 V5):
# - lb23-no-pending-name: a pending lease names no host, though no ready lease holds it.
# - lb24-pending-per-member: a pending lease's member is used when no ready lease has that member, though ready leases hold the host.
#
# The cases, by -Case: updated, created, second, unlisted, region, refused, expired (a person's deploy); placed, none, quick, run-refused
# (a provisioning run); and of labels, label-ticket, label-keyword, label-newest, label-unlisted, label-pending, label-expired,
# label-released, label-platform, label-project, label-pending-beside-ready,
# label-pending-newest, label-pending-expired, label-pending-elsewhere, label-text, label-member, label-folder, label-locked (a person's deploy), label-placed,
# label-older, label-quick (a provisioning run); and of for, for-deploy, for-both, for-newest, for-apart, for-unlisted,
# for-pending, for-pending-alone, for-expired, for-released, for-platform, for-project (a person's deploy), for-placed, for-older, for-quick (a
# provisioning run). A run's own lease state file that is not valid is
# test-unmet-host-provision-size.ps1's: such a run ends before it names anything. A host whose record is gone when a run names it is test-unmet-host-provision-success.ps1's.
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
$startSteps = $script:HpRunHead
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
  # The type a run gives a plain m lease's host (D217 M1), so that a second run finds it and may quick start.
  $type = if ($Platform -ceq 'linux/arm64') { 'c9g.xlarge' } else { 'c8a.xlarge' }
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists:$Exists
  $aws['cloudformation describe-stacks'] = if ($Exists) { @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId $type)) } else { @((New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $hostId $type)) }
  $aws['ec2 describe-instances'] = @((New-HpDescribe -Id $hostId -Type $type))
  if ($Naming.Count -gt 0) { $aws['ec2 create-tags'] = $Naming }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @(); locks = @{ leases = (Join-Path $H.StateDir 'leases.lock') } }
}
# A home whose registry holds swimcoach's record and the one given, with the project list given, or none for $List empty, and what a sync copies,
# so that nothing is said on stderr but what a case looks for.
function Initialize-HnHome($H, [string]$Record, [string]$List) {
  if ($List) { Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($Record)) -ProjectsText $List }
  else { Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($Record)) -NoProjects }
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
}
# One stored lease with a `for` and a label ('' for none of either), in state.md's order, `for` first, made at $CreatedAt, long ago. A `ready` one is live unless -Expired.
# **A `ready` one with no alias file, beside a lease that the run places, MUST have -Soon**, so that it expires first: the project's
# stable alias follows the lease that expires last and copies its alias file (docs/state.md, "A project's stable alias"), and with
# none to copy the run logs `place alias failed`.
function New-HnLease([string]$Id, [string]$State, [string]$Label = '', [string]$Project = 'agentspace', [string]$Platform = 'linux/arm64', [string]$CreatedAt = '2026-11-21T00:00:00Z', [switch]$Expired, [switch]$Soon, [string]$For = '') {
  $r = [ordered]@{ id = $Id; project = $Project; state = $State; platform = $Platform; profile = 'agent-linux'; size = 'm' }
  if ($For) { $r['for'] = $For }
  if ($Label) { $r['label'] = $Label }
  $r['ttl_seconds'] = 3600
  $r['created_at'] = $CreatedAt
  if ($State -cne 'pending') {
    $r['expires_at'] = if ($Expired) { '2026-11-21T01:00:00Z' }
    elseif ($Soon) { [DateTime]::UtcNow.AddMinutes(30).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture) }
    else { '2099-01-01T00:00:00Z' }
  }
  if ($State -ceq 'released') { $r['released_at'] = '2026-11-21T00:10:00Z' }
  if ($State -ceq 'ready') { $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-$($Id.Substring(0, 8))"; user = 'ubuntu' } }
  $r['driver'] = 'ec2'
  $r
}
# Writes the lease state file with the records given, which MUST be valid: a case that wants one that is not writes its text itself.
function Set-HnLeases($H, $Records) {
  $json = ConvertTo-Json -InputObject ([ordered]@{ version = 0; leases = @($Records) }) -Compress -Depth 8
  if (-not (Test-ConformanceSchema -Json $json -Schema 'state/leases.state.schema.json')) { throw 'The case wrote a lease state file that does not validate against its schema.' }
  Set-HpLeases $H $Records
}

# ---- What a case compares ----------------------------------------------------------------------------------------------
function Get-HnTagCalls($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq $tagCall }) }
# Each naming call has exactly the arguments the spec gives, in order, each whole, and there are $Count of them.
# -Labels is the label each call names the host by, in the calls' order, '' for no label; the last one stands for every call after it.
# -Fors is in the same way whom each call says the host is for, '' for the host's own project.
function Add-HnCallProblems($P, $Calls, [int]$Count, [string]$Platform = 'linux/arm64', [string]$Region = 'us-east-2', [string[]]$Labels = @(''), [string[]]$Fors = @(''), [switch]$Unreadable) {
  $tags = @(Get-HnTagCalls $Calls)
  if ($tags.Count -ne $Count) { $P.Add("ec2 create-tags was called $($tags.Count) time(s), not $Count") }
  for ($n = 0; $n -lt $tags.Count; $n++) {
    $label = $Labels[[Math]::Min($n, $Labels.Count - 1)]
    $whom = $Fors[[Math]::Min($n, $Fors.Count - 1)]
    $want = Get-CnCallArguments -Unreadable:$Unreadable -InstanceId $hostId -Project 'agentspace' -Platform $Platform -Label $label -For $whom -Region $Region
    $got = @($tags[$n]['a'])
    if ($got.Count -ne $want.Count) { $P.Add("The naming call has $($got.Count) arguments, not $($want.Count)"); continue }
    for ($i = 0; $i -lt $want.Count; $i++) { if ([string]$got[$i] -cne $want[$i]) { $P.Add("Argument $($i + 1) of the naming call is not '$($want[$i])': it is '$($got[$i])'") } }
  }
}
# A person's deploy reads the machine's type before naming it. A run names the host after the stack read and
# gets the type from the start step's first call (D261 G11). A run also looks at the ready host before deploy.
function Add-HnPlaceProblems($P, $Calls, [switch]$Create, [switch]$Run, [string]$Region = 'us-east-2') {
  # A creation's one read of agentspace-shared, exactly, and none for a stack that is updated (#0646).
  foreach ($m in (Get-HpSharedReadProblems $Calls $(if ($Create) { 'Create' } else { 'Update' }))) { $P.Add($m) }
  $want = @('aws cloudformation describe-stacks')
  if ($Create) { $want += @('aws ssm get-parameter', 'aws cloudformation describe-stacks') }
  if ($Run) { $want += $script:HpLookCall }
  $want += @('aws cloudformation deploy', 'aws cloudformation describe-stacks')
  if ($Run) { $want += @($tagCall, $script:HpLookCall) }
  else { $want += @($script:HpLookCall, $tagCall) }
  $got = @(Get-HpSequence $Calls | Select-Object -First $want.Count)
  if (($got -join ',') -cne ($want -join ',')) { $P.Add("The first calls are not $($want -join ', '): they are $($got -join ', ')"); return }
  for ($i = 0; $i -lt $want.Count; $i++) {
    if ($want[$i] -ceq $script:HpLookCall -and (@($Calls)[$i]['a'] -join ' ') -cne (Get-HpLookArguments $hostId $Region)) {
      $P.Add("EC2 call $($i + 1) did not read the host's own instance in its region")
    }
  }
}
# The naming call came within 25 seconds of the call before it, by the time each stand-in logged: the program waits 30 for the lease
# state lock, and both are a pwsh's start apart when it waits for nothing.
function Add-HnPromptProblems($P, $Calls) {
  for ($i = 1; $i -lt $Calls.Count; $i++) {
    if ($Calls[$i]['kind'] -ne 'aws' -or (Get-HpCallName $Calls[$i]) -cne $tagCall) { continue }
    $gap = [TimeSpan]::FromTicks([long]$Calls[$i]['t'] - [long]$Calls[$i - 1]['t']).TotalSeconds
    if ($gap -ge 25) { $P.Add("The naming call came $([int]$gap) seconds after the call before it: it waited for the lease state lock") }
  }
}
# `cloudformation deploy` has the one tag it always had, project=<stack>, and nothing of the two.
function Add-HnDeployArgumentProblems($P, $Calls, [string]$Platform = 'linux/arm64') {
  $deploys = @($Calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq 'aws cloudformation deploy' })
  if ($deploys.Count -ne 1) { $P.Add("cloudformation deploy was called $($deploys.Count) time(s), not once"); return }
  $a = @($deploys[0]['a'] | ForEach-Object { [string]$_ })
  $at = [Array]::IndexOf($a, '--tags')
  if ($at -lt 0 -or $at + 1 -ge $a.Count -or $a[$at + 1] -cne "project=$(Get-PfStack 'agentspace' $Platform)") { $P.Add('cloudformation deploy has no --tags project=<stack>') }
  elseif ($at + 2 -lt $a.Count -and $a[$at + 2] -cne '--parameter-overrides') { $P.Add('cloudformation deploy has a tag more than project=<stack>') }
  # A tag's `Key=` stands alone at an argument's start. The parameter SshPublicKey=<key> of a deploy that creates a stack is none.
  if (@($a | Where-Object { $_.StartsWith('Key=', [StringComparison]::Ordinal) -or $_.Contains('agentspace - ') }).Count -gt 0) { $P.Add('cloudformation deploy holds something of the host''s name') }
}
# Stderr says that the host was not named exactly $Count times, each the one line for $Why, and holds nothing of what AWS said.
function Add-HnWarningProblems($P, $Run, [int]$Count, [string]$Why = '') {
  # Get-HpLines gives its lines as one object, so the parentheses are what makes the pipe take them one by one.
  $said = @((Get-HpLines $Run.Stderr) | Where-Object { $_.Contains('EC2 console') })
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
  @{ Key = 'updated'; Say = 'a deploy of a host whose stack is there names it once, after the stack is read and before the sync, with hostname architect, says nothing of it, and gives cloudformation deploy no tag of the two'
    Platform = 'linux/arm64'; State = 'ready'; List = (New-HnList); Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'created'; Say = 'a deploy that makes the host''s stack names the new instance once, after the stack is read and before the sync, with hostname architect, and gives cloudformation deploy no tag of the two'
    Platform = 'linux/arm64'; State = 'creating'; List = (New-HnList); Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'second'; Say = 'a deploy of a linux/amd64 host whose project''s entry names that platform second names it with hostname architect-amd64'
    Platform = 'linux/amd64'; State = 'ready'; List = (New-HnList @('linux/arm64', 'linux/amd64')); Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt4-always-first, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'unlisted'; Say = 'a deploy of a host with no project list sets both tags with hostname architect'
    Platform = 'linux/arm64'; State = 'ready'; List = ''; Region = 'us-east-2'; Plants = 'plants nt3-deploy-unnamed, nt6-unlisted-named, nt7-tag-missing' }
  @{ Key = 'region'; Say = 'a deploy of a host whose record says us-east-1, with us-east-2 the current region, names it in us-east-1'
    Platform = 'linux/arm64'; State = 'ready'; List = (New-HnList); Region = 'us-east-1'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, nt13-region-default' }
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
    Add-HnCallProblems $p $calls 1 $f.Platform $f.Region
    Add-HnPlaceProblems $p $calls -Create:(-not $exists) -Region $f.Region
    Add-HnDeployArgumentProblems $p $calls $f.Platform
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}

# ---- A label, in a person's deploy (D210 Y9) ---------------------------------------------------------------------------
# A person's deploy reads the leases for the host's name alone, so each case here gives it a lease state file and reads the one call.
# `Label` is the label that names the host, '' for no label, and only an unreadable lease file leaves out the Name tag.
# `For` is whom the name says the host is for, '' for its own project. A case with `Case` is picked by it, and every other by
# label-<Key>.
$other = '33333333-3333-4333-8333-333333333333'
$early = '2026-11-20T00:00:00Z'
$late = '2026-11-22T00:00:00Z'
$labelForms = @(
  @{ Key = 'ticket'; Say = 'a deploy of a host that a ready lease with the label #0586 holds names it by that ticket, after its hostname'
    Leases = { @((New-HnLease $firstLease 'ready' '#0586')) }; Label = '#0586'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, lb16-number-over-label' }
  @{ Key = 'keyword'; Say = 'a deploy of a host that a ready lease with the label Security_Test holds names it by that keyword, as it is stored'
    Leases = { @((New-HnLease $firstLease 'ready' 'Security_Test')) }; Label = 'Security_Test'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, lb16-number-over-label' }
  @{ Key = 'newest'; Say = 'of three ready leases, a deploy takes the label of the newest that has one, though an older one with a label stands after it in the file and the newest of all has none'
    Leases = { @((New-HnLease $other 'ready' '' -CreatedAt $late), (New-HnLease $firstLease 'ready' 'newer'), (New-HnLease $secondLease 'ready' 'older' -CreatedAt $early)) }; Label = 'newer'
    Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, lb10-oldest-label, lb16-number-over-label' }
  @{ Key = 'unlisted'; Say = 'a deploy of a host with no project list, names it by its ready lease''s label'
    Leases = { @((New-HnLease $firstLease 'ready' '#0586')) }; NoList = $true; Label = '#0586'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing' }
  @{ Key = 'pending'; Say = 'a deploy of a host that no ready lease holds, whose one lease with a label is pending, names it by that label'
    Leases = { @((New-HnLease $firstLease 'pending' 'architect')) }; Label = 'architect'; Plants = 'plants nt3-deploy-unnamed, lb23-no-pending-name' }
  @{ Key = 'pending-beside-ready'; Say = 'a deploy of a host that a ready lease with no label holds names it by its hostname, though a pending lease with a label waits'
    Leases = { @((New-HnLease $secondLease 'ready' -CreatedAt $early), (New-HnLease $firstLease 'pending' 'architect')) }; Plants = 'plants nt3-deploy-unnamed, lb11-pending-label, lb24-pending-per-member' }
  @{ Key = 'pending-newest'; Say = 'of three pending leases on a host that no ready lease holds, a deploy takes the label of the newest that has one, though an older one with a label stands after it in the file and the newest of all has none'
    Leases = { @((New-HnLease $other 'pending' -CreatedAt $late), (New-HnLease $firstLease 'pending' 'newer'), (New-HnLease $secondLease 'pending' 'older' -CreatedAt $early)) }; Label = 'newer'
    Plants = 'plants nt3-deploy-unnamed, lb23-no-pending-name' }
  @{ Key = 'pending-expired'; Say = 'a deploy of a host whose one ready lease has expired names it by the label of its pending lease, and not by the expired one''s'
    Leases = { @((New-HnLease $secondLease 'ready' 'older' -CreatedAt $early -Expired), (New-HnLease $firstLease 'pending' 'architect')) }; Label = 'architect'
    Plants = 'plants nt3-deploy-unnamed, lb12-expired-label, lb23-no-pending-name' }
  @{ Key = 'pending-elsewhere'; Say = 'a deploy of a host that no ready lease holds takes no label of a pending lease on another platform or of another project: the host has its hostname'
    Leases = { @((New-HnLease $firstLease 'pending' 'architect' -Platform 'linux/amd64'), (New-HnLease $secondLease 'pending' 'architect' -Project 'other')) }; Plants = 'plants nt3-deploy-unnamed' }
  @{ Key = 'expired'; Say = 'a deploy names a host whose one lease with a label has expired by its hostname'
    Leases = { @((New-HnLease $firstLease 'ready' 'architect' -Expired)) }; Plants = 'plants nt3-deploy-unnamed, lb12-expired-label' }
  @{ Key = 'released'; Say = 'a deploy names a host whose one lease with a label is released, before its expires_at, by its hostname'
    Leases = { @((New-HnLease $firstLease 'released' 'architect')) }; Plants = 'plants nt3-deploy-unnamed, lb13-released-label' }
  @{ Key = 'platform'; Say = 'a deploy of the project''s linux/arm64 host does not take the label of its ready lease on linux/amd64: the host has its hostname'
    Leases = { @((New-HnLease $firstLease 'ready' 'architect' -Platform 'linux/amd64')) }; Plants = 'plants nt3-deploy-unnamed, lb14-other-platform-label' }
  @{ Key = 'project'; Say = 'a deploy does not take the label of another project''s ready lease on the same platform: the host has its hostname'
    Leases = { @((New-HnLease $firstLease 'ready' 'architect' -Project 'other')) }; Plants = 'plants nt3-deploy-unnamed, lb15-other-project-label' }
  @{ Key = 'text'; Say = 'with a lease state file that is not JSON, a deploy sets the tag agentspace alone and leaves the Name as it is, and says nothing of it'
    Write = { param($H) Write-HpFile -H $H -Path (Get-HpLeasesFile $H) -Text "This is not a lease state file.`n" }; Plants = 'plants nt3-deploy-unnamed, nt7-tag-missing, lb17-number-though-unreadable' }
  @{ Key = 'member'; Say = 'with a lease state file that is not valid for one label alone, #586 with three digits, a deploy sets the tag agentspace alone and leaves the Name as it is'
    Write = { param($H) Set-HpLeases $H @((New-HnLease $firstLease 'ready' '#586')) }; Plants = 'plants nt3-deploy-unnamed, nt7-tag-missing, lb17-number-though-unreadable' }
  @{ Key = 'folder'; Say = 'with a folder where the lease state file belongs, which cannot be read, a deploy sets the tag agentspace alone and leaves the Name as it is'
    Write = { param($H) New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path (Get-HpLeasesFile $H)) | Out-Null }; Plants = 'plants nt3-deploy-unnamed, nt7-tag-missing, lb17-number-though-unreadable' }
  @{ Key = 'locked'; Say = 'a deploy during which another program holds the lease state lock names the host by its ready lease''s label with no wait for it, the leases being read without the lock'
    Leases = { @((New-HnLease $firstLease 'ready' '#0586')) }; Label = '#0586'; Locked = $true; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, lb16-number-over-label, lb18-reads-under-the-lock' }
  @{ Case = 'for-deploy'; Say = 'a deploy of a host that a ready lease with for alpha holds names it for alpha, by its hostname'
    Leases = { @((New-HnLease $firstLease 'ready' -For 'alpha')) }; For = 'alpha'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, fr4-name-ignores-for, fr6-for-with-the-label' }
  @{ Case = 'for-both'; Say = 'a deploy of a host that a ready lease with for alpha and the label #0660-win-11 holds names it for alpha, by the ticket and its word'
    Leases = { @((New-HnLease $firstLease 'ready' '#0660-win-11' -For 'alpha')) }; For = 'alpha'; Label = '#0660-win-11'; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, fr4-name-ignores-for, lb16-number-over-label' }
  @{ Case = 'for-newest'; Say = 'of three ready leases, a deploy takes the for of the newest that has one, though an older one with a for stands after it in the file and the newest of all has none'
    Leases = { @((New-HnLease $other 'ready' -CreatedAt $late), (New-HnLease $firstLease 'ready' -For 'newer'), (New-HnLease $secondLease 'ready' -For 'older' -CreatedAt $early)) }; For = 'newer'
    Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, fr4-name-ignores-for, fr5-oldest-for' }
  @{ Case = 'for-apart'; Say = 'of a newer ready lease with a label alone and an older one with a for alone, a deploy takes the label of the one and the for of the other'
    Leases = { @((New-HnLease $secondLease 'ready' -For 'alpha' -CreatedAt $early), (New-HnLease $firstLease 'ready' 'architect')) }; For = 'alpha'; Label = 'architect'
    Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, fr4-name-ignores-for, fr6-for-with-the-label, lb16-number-over-label' }
  @{ Case = 'for-unlisted'; Say = 'a deploy with no project list or label uses the hostname and the lease''s for'
    Leases = { @((New-HnLease $firstLease 'ready' -For 'alpha')) }; NoList = $true; For = 'alpha'; Plants = 'plants nt3-deploy-unnamed, nt7-tag-missing' }
  @{ Case = 'for-pending'; Say = 'a deploy of a host that a ready lease with no for holds names it for its own project, though a pending lease with a for waits'
    Leases = { @((New-HnLease $secondLease 'ready' -CreatedAt $early), (New-HnLease $firstLease 'pending' -For 'alpha')) }; Plants = 'plants nt3-deploy-unnamed, nt5-arch-before-system, nt7-tag-missing, fr7-pending-for, lb24-pending-per-member' }
  @{ Case = 'for-pending-alone'; Say = 'a deploy of a host that no ready lease holds names it for the for of its pending lease, by that lease''s label'
    Leases = { @((New-HnLease $firstLease 'pending' '#0660-win-11' -For 'alpha')) }; For = 'alpha'; Label = '#0660-win-11'; Plants = 'plants nt3-deploy-unnamed, fr4-name-ignores-for, lb23-no-pending-name' }
  @{ Case = 'for-expired'; Say = 'a deploy names a host whose one lease with a for has expired for its own project'
    Leases = { @((New-HnLease $firstLease 'ready' -For 'alpha' -Expired)) }; Plants = 'plants nt3-deploy-unnamed, fr8-expired-for' }
  @{ Case = 'for-released'; Say = 'a deploy names a host whose one lease with a for is released, before its expires_at, for its own project'
    Leases = { @((New-HnLease $firstLease 'released' -For 'alpha')) }; Plants = 'plants nt3-deploy-unnamed, fr9-released-for' }
  @{ Case = 'for-platform'; Say = 'a deploy of the project''s linux/arm64 host does not take the for of its ready lease on linux/amd64: the host is named for its own project'
    Leases = { @((New-HnLease $firstLease 'ready' -For 'alpha' -Platform 'linux/amd64')) }; Plants = 'plants nt3-deploy-unnamed, fr13-other-platform-for' }
  @{ Case = 'for-project'; Say = 'a deploy does not take the for of another project''s ready lease on the same platform: the host is named for its own project'
    Leases = { @((New-HnLease $firstLease 'ready' -For 'alpha' -Project 'other')) }; Plants = 'plants nt3-deploy-unnamed, fr14-other-project-for' }
)
foreach ($form in $labelForms) {
  $picked = if ($form.ContainsKey('Case')) { $form.Case } else { "label-$($form.Key)" }
  if (-not (Get-Selected $picked)) { continue }
  $f = @{ Leases = $null; Write = $null; Label = ''; For = ''; NoList = $false; Locked = $false }
  foreach ($k in @($form.Keys)) { $f[$k] = $form[$k] }
  $story = if ($form.ContainsKey('Case')) { 'D248' } else { 'D210 Y9' }
  $name = "${nm}: $($f.Say) ($story; $($f.Plants))"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-HnHome $h (New-HnRecord) $(if ($f.NoList) { '' } else { New-HnList })
    if ($f.Leases) { Set-HnLeases $h @(& $f.Leases) } else { & $f.Write $h }
    Set-HnScenario $h $s -Exists
    $held = $null
    try {
      if ($f.Locked) { $held = Hold-HpLock -H $h -Path (Join-Path $h.StateDir 'leases.lock') }
      $r = Invoke-HpOperator -H $h -S $s -Arguments @('deploy', '-Host', 'agentspace')
    } finally { if ($held) { $held.Dispose() } }
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 1 -Unreadable:($null -ne $f.Write) -Labels @($f.Label) -Fors @($f.For)
    Add-HnPlaceProblems $p $calls
    Add-HnDeployArgumentProblems $p $calls
    if ($f.Locked) { Add-HnPromptProblems $p $calls }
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
# A run keeps each lease's label and for as they were, and gives none to a lease that had none.
function Add-HnLabelProblems($P, $H, $Leases) {
  $now = @(Read-HpLeases $H)
  foreach ($was in @($Leases)) {
    $is = @($now | Where-Object { $_['id'] -ceq $was['id'] }) | Select-Object -First 1
    if ($null -eq $is) { $P.Add('A lease is gone from the lease state file'); continue }
    foreach ($member in 'label', 'for') {
      if ($was.Contains($member) -ne $is.ContainsKey($member) -or [string]$was[$member] -cne [string]$is[$member]) { $P.Add("A lease's $member is '$($is[$member])', not '$($was[$member])'") }
    }
  }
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
    Add-HnPlaceProblems $p $calls -Run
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
    Add-HnPlaceProblems $p $calls -Run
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
    $want = 'run begun,deploy done,name failed,start done,' + $script:HpSetupShape + ',record done,place done placed=1,name failed,run done'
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
# ---- A label, in a provisioning run (D210 Y9) --------------------------------------------------------------------------
$runForms = @(
  @{ Key = 'placed'; Say = 'a provisioning run that places a lease with the label #0586, on a host that no ready lease holds, names the host by that ticket after its deploy, while the lease is pending, and again as its last call of all'
    Leases = { @((New-HnLease $firstLease 'pending' '#0586')) }; Labels = @('#0586'); Plants = 'plants nt2-run-unnamed, nt3-deploy-unnamed, lb16-number-over-label, lb23-no-pending-name' }
  @{ Key = 'older'; Say = 'a provisioning run that places a lease with no label, on a host that an older ready lease with one holds, names the host by that label both times'
    Leases = { @((New-HnLease $secondLease 'ready' 'architect' -CreatedAt $early -Soon), (New-HnLease $firstLease 'pending')) }; Labels = @('architect'); Plants = 'plants nt2-run-unnamed, nt3-deploy-unnamed, lb16-number-over-label' }
  @{ Case = 'for-placed'; Say = 'a provisioning run that places a lease with for alpha, on a host that no ready lease holds, names the host for alpha after its deploy, while the lease is pending, and again as its last call of all, and keeps the for in the record'
    Leases = { @((New-HnLease $firstLease 'pending' -For 'alpha')) }; Fors = @('alpha'); Plants = 'plants nt2-run-unnamed, nt3-deploy-unnamed, fr2-not-in-record, fr4-name-ignores-for, lb23-no-pending-name' }
  @{ Case = 'for-older'; Say = 'a provisioning run that places a lease with no for, on a host that an older ready lease with one holds, names the host for it both times'
    Leases = { @((New-HnLease $secondLease 'ready' -For 'alpha' -CreatedAt $early -Soon), (New-HnLease $firstLease 'pending')) }; Fors = @('alpha'); Plants = 'plants nt2-run-unnamed, nt3-deploy-unnamed, fr2-not-in-record, fr4-name-ignores-for, fr6-for-with-the-label' }
)
foreach ($form in $runForms) {
  $picked = if ($form.ContainsKey('Case')) { $form.Case } else { "label-$($form.Key)" }
  if (-not (Get-Selected $picked)) { continue }
  $f = @{ Labels = @(''); Fors = @('') }
  foreach ($k in @($form.Keys)) { $f[$k] = $form[$k] }
  $story = if ($form.ContainsKey('Case')) { 'D248' } else { 'D210 Y4, Y9' }
  $name = "${nm}: $($f.Say) ($story; $($f.Plants))"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HnLeases $h @(& $f.Leases)
    Set-HnScenario $h $s -Exists
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 2 -Labels $f.Labels -Fors $f.Fors
    Add-HnPlaceProblems $p $calls -Run
    if ($calls.Count -eq 0 -or (Get-HpCallName $calls[-1]) -cne $tagCall) { $p.Add('The run''s last call is not the one that names the host') }
    $shape = Get-HnShapeProblem (Read-HpLog $h 'agentspace') "$startSteps,place done placed=1,run done"
    if ($shape) { $p.Add($shape) }
    Add-HnPlacedProblems $p $h $firstLease
    Add-HnLabelProblems $p $h (& $f.Leases)
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'label-quick') {
  $name = "${nm}: a quick start that places a lease with the label Security_Test, beside an older ready lease with another, names the host once, by the new lease's label (D210 Y4, Y9; plants nt2-run-unnamed, lb10-oldest-label, lb16-number-over-label)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    # A first run, a full one, records full_run_at and the fingerprint, so that the next run is a quick start.
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HnLeases $h @((New-HnLease $firstLease 'pending'))
    Set-HnScenario $h $s -Exists
    $first = Invoke-HnProvision $h $s
    if ($first.TimedOut -or $first.ExitCode -ne 0 -or ([IO.File]::ReadAllText((Get-HpHostsFile $h))) -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $p.Add('The first run, a full run, did not leave what a quick start needs') }
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    $leases = @((New-HnLease $firstLease 'ready' 'architect' -CreatedAt $early), (New-HnLease $secondLease 'pending' 'Security_Test'))
    Set-HnLeases $h $leases
    Set-HnScenario $h $s -Exists
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 1 -Labels @('Security_Test')
    if ($calls.Count -eq 0 -or (Get-HpCallName $calls[-1]) -cne $tagCall) { $p.Add('The run''s last call is not the one that names the host') }
    $second = [pscustomobject]@{ Lines = @((Read-HpLog $h 'agentspace').Lines | Select-Object -Skip $before) }
    $shape = Get-HnShapeProblem $second 'run begun,quick begun,start done,record done,place done placed=1,run done'
    if ($shape) { $p.Add($shape) }
    Add-HnPlacedProblems $p $h $secondLease
    Add-HnLabelProblems $p $h $leases
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'for-quick') {
  $name = "${nm}: a quick start that places a lease with for beta, beside an older ready lease with another, names the host once, for beta (D248; plants nt2-run-unnamed, fr2-not-in-record, fr4-name-ignores-for, fr5-oldest-for)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    # A first run, a full one, records full_run_at and the fingerprint, so that the next run is a quick start.
    Initialize-HnHome $h (New-HnRecord) (New-HnList)
    Set-HnLeases $h @((New-HnLease $firstLease 'pending'))
    Set-HnScenario $h $s -Exists
    $first = Invoke-HnProvision $h $s
    if ($first.TimedOut -or $first.ExitCode -ne 0 -or ([IO.File]::ReadAllText((Get-HpHostsFile $h))) -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $p.Add('The first run, a full run, did not leave what a quick start needs') }
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    $leases = @((New-HnLease $firstLease 'ready' -For 'alpha' -CreatedAt $early), (New-HnLease $secondLease 'pending' -For 'beta'))
    Set-HnLeases $h $leases
    Set-HnScenario $h $s -Exists
    $r = Invoke-HnProvision $h $s
    $calls = @(Get-HpCalls $s)
    Add-HpRunProblems $p $r 0
    Add-HnCallProblems $p $calls 1 -Fors @('beta')
    if ($calls.Count -eq 0 -or (Get-HpCallName $calls[-1]) -cne $tagCall) { $p.Add('The run''s last call is not the one that names the host') }
    $second = [pscustomobject]@{ Lines = @((Read-HpLog $h 'agentspace').Lines | Select-Object -Skip $before) }
    $shape = Get-HnShapeProblem $second 'run begun,quick begun,start done,record done,place done placed=1,run done'
    if ($shape) { $p.Add($shape) }
    Add-HnPlacedProblems $p $h $secondLease
    Add-HnLabelProblems $p $h $leases
    Add-HnWarningProblems $p $r 0
    Write-HpProblems $name $p
  }
}
Exit-ConformanceRun
