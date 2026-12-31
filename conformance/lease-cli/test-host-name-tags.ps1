#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# What a `create` that is `ready` does to name its lease's host in the EC2 console (E1.15-T02-S14, #0585; D210 Y1, Y2, Y4), from
# docs/operator.md, "The host's name in the EC2 console", and docs/lease-api.md, "Messages". From v1.15 such a create makes one
# `aws ec2 create-tags` call more, once its lease is recorded and the lease state lock is let go, ended after 10 seconds, whose
# failure fails nothing and raises one line on stderr. No other command, and no other answer of `create`, makes the call.
#
# - It drives the program that AGENTSPACE_CMD names, only through the harness, as a separate process, in a throwaway home with a
#   throwaway CA. Every case has a home of its own.
# - The AWS CLI is always a stand-in (harness.ps1, "The AWS stand-in"), named through AGENTSPACE_AWS_CMD, and a provisioning run is
#   always a stand-in (provision-standin.ps1). No case reaches AWS or makes a host, so none shows that AWS sets the tags.
# - What the call and the name MUST be comes from ..\console-name-common.ps1 alone. No name is written in this file.
# - Each case counts every call its command made, in order, and compares each whole.
#
# Plants. Each case names plants it certainly fails on, and not every one, or says why it has none (docs/conformance.md, "v1.15-T02-S14's cases and plants"):
# - nt1-create-unnamed: a ready create makes no such call.
# - nt4-always-first: host-001 replaces the hostname when there is no label.
# - nt5-arch-before-system: the name has the architecture before the system.
# - nt6-unlisted-named: a host with no list entry loses the Name tag.
# - nt7-tag-missing: the call has no tag `agentspace`.
# - nt8-failure-fails-create: a call that fails, fails the create.
# - nt10-under-the-lock: the call is made while the lease state lock is held.
# - nt11-no-bound: the call is not ended after 10 seconds.
# - nt12-pending-named: a create that is not `ready` makes the call too.
# - nt13-region-default: the call goes to us-east-2 whatever the host's record says.
# - nt14-id-in-warning: the warning holds the instance ID.
#
# The cases:
#   HN1 to HN5    A ready create on each platform, with the platform listed first or second.
#   HN6 and HN7   A project with two hosts, each named by its own hostname, and one whose second platform has no host.
#   HN8 to HN11   A host with no number: both tags, including its hostname.
#   HN12          A host in another region.
#   HN13 to HN16  A call that is refused, one with an expired sign-in, one with no answer, and a host whose record has no instance ID.
#   HN17          The lease state lock while the call waits.
#   HN18 to HN23  What makes no such call: a `pending` and an `unsatisfiable` create, `renew`, `touch`, `release` and `get`.
# With no AWS program, OF7 in test-sign-in-expired.ps1 now fails at the machine read before naming.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-host-name-tags.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot '..\console-name-common.ps1')
Assert-ConformanceCanRun

$script:NtHarness = Join-Path $PSScriptRoot 'harness.ps1'
$script:NtProject = 'tagcase'
# A second host's instance, made up like the harness's own.
$script:NtOtherInstanceId = 'i-' + ('0' * 16) + '2'
$script:NtCheck = 'sts get-caller-identity --region us-east-2 --output json'
$named = 'operator.md#the-hosts-name-in-the-ec2-console; D210'

# --- Helpers -------------------------------------------------------------------------------------------------------

function New-NtProblems { return , [System.Collections.Generic.List[string]]::new() }

# The project's host on $Platform, `ready` at the platform's type of $Size and held by the harness's holder lease, so that a create there is
# `ready`. -NoHolder leaves the holder out, so that a create is `pending` (D153 F1).
function Set-NtHost {
  param([Parameter(Mandatory)]$Lab, [string]$Platform = 'linux/arm64', [string]$Size = 'm', [string]$Region = '', [switch]$NoInstanceId, [switch]$NoHolder)
  $record = New-LpHostRecord -Project $script:NtProject -Platform $Platform -InstanceType $script:LpPlatform[$Platform].Type[$Size] -NoInstanceId:$NoInstanceId
  # `region` stands before `stack`, as state.md orders a record.
  if ($Region) { $record = $record.Replace(',"stack":', ',"region":"' + $Region + '","stack":') }
  [void](Set-LpHosts -Lab $Lab -Records @($record))
  if (-not $NoHolder) { [void](Add-ConformanceHolderLease -ConformanceHome $Lab -Project $script:NtProject -Platform $Platform) }
}

# The project's hosts on two platforms, each `ready` at the platform's m type, held by a holder lease of its own, and on the instance
# that $Instances gives it by its platform.
function Set-NtTwoHosts {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][hashtable]$Instances)
  $records = @(foreach ($platform in @($Instances.Keys | Sort-Object)) {
      New-LpHostRecord -Project $script:NtProject -Platform $platform -InstanceType $script:LpPlatform[$platform].Type['m'] -InstanceId $Instances[$platform]
    })
  [void](Set-LpHosts -Lab $Lab -Records $records)
  foreach ($platform in @($Instances.Keys | Sort-Object)) { [void](Add-ConformanceHolderLease -ConformanceHome $Lab -Project $script:NtProject -Platform $platform) }
}

# The project list with one entry, whose platforms are those given, in their order, or none, which is linux/arm64 alone.
function Set-NtList {
  param([Parameter(Mandatory)]$Lab, [string[]]$Platforms = @(), [string]$Name = $script:NtProject)
  $items = @($Platforms | ForEach-Object { @{ platform = $_; approved = '2026-11-20' } })
  if ($items.Count -gt 0) { Set-LpProjects -Lab $Lab -Entries @((New-LpProjectEntry -Name $Name -Platforms $items)) }
  else { Set-LpProjects -Lab $Lab -Entries @((New-LpProjectEntry -Name $Name)) }
}

# The problems with the calls the AWS stand-in $Name recorded: exactly those of $Want, in order, each whole.
function Get-NtCallProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Want)
  $p = New-NtProblems
  $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $Lab -Name $Name
  if ($calls.Count -ne $Want.Count) { $p.Add("The AWS stand-in was started $($calls.Count) time(s), not $($Want.Count)") }
  for ($i = 0; $i -lt [Math]::Min($calls.Count, $Want.Count); $i++) {
    if ($calls[$i] -cne $Want[$i]) { $p.Add("Call $($i + 1) is not '$($Want[$i])': it is '$($calls[$i])'") }
  }
  return , $p
}

# The call that names the project's host, as Get-NtCallProblems compares it.
function Get-NtNaming {
  param([string]$Platform = 'linux/arm64', [string]$Region = 'us-east-2', [string]$InstanceId = $script:ConformanceInstanceId)
  Get-CnCallLine -InstanceId $InstanceId -Project $script:NtProject -Platform $Platform -Region $Region
}

# Runs a create that MUST be `ready` on $Platform, with the AWS stand-in 'nt' whose answer to the naming call is $NameAnswer, and
# returns its problems: the lease document and its record as every ready create has them, one record and one lease's files more and the
# registry and the project list as they were, and exactly the calls given. A second create in one home gives -AwsName, a stand-in of its own. With -Why the create MUST also say, on stderr, exactly the one
# line for that reason, and with none stderr MUST be empty. $script:NtRun is the run.
function Get-NtReadyProblems {
  param(
    [Parameter(Mandatory)]$Lab, [string]$Platform = 'linux/arm64', [string]$Size = 'm', [Parameter(Mandatory)][string[]]$Calls,
    [string]$NameAnswer = 'works', [string]$Why = '', [string]$AwsName = 'nt'
  )
  $standIn = New-PvStandIn -Lab $Lab -Name "run-$AwsName"
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name $AwsName -NameAnswer $NameAnswer
  $before = Get-LpSnapshot $Lab
  $run = Invoke-LpCreate -Lab $Lab -Project $script:NtProject -Extra @('--platform', $Platform, '--size', $Size) -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $script:NtRun = $run
  $said = [string]$run.Stderr
  # The line is judged by itself, and the rest of the run as one that says nothing.
  if ($Why -and $run.ExitCode -eq 0) { $run.Stderr = ''; $run.StderrBytes = [byte[]]@() }
  $p = Get-LpReadyProblems -Lab $Lab -Run $run -Project $script:NtProject -Platform $Platform -Size $Size
  if ($run.TimedOut) { $p.Add('The command did not end within its limit') }
  if ($Why) {
    if ($said -cne (Get-CnCreateWarning -Why $Why)) { $p.Add("Stderr is not exactly the one line that the host could not be named: $(ConvertTo-ConformanceMasked $said.Trim())") }
    if ($said.Contains($script:ConformanceInstanceId)) { $p.Add('Stderr holds the instance ID') }
    if (-not (Test-CcNoBackendWords $said)) { $p.Add('Stderr names a backend, a place or a machine') }
  }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
  foreach ($x in (Get-NtCallProblems -Lab $Lab -Name $AwsName -Want $Calls)) { $p.Add($x) }
  return , $p
}

# The child a naming call that hangs started, by the file it writes: 'none' when there is no file, 'unreadable', 'running' or 'gone'. It is
# found by its process ID and its start time together, since an ID alone can be reused. -End stops one that is running, since this check
# started it.
function Get-NtChildState {
  param([Parameter(Mandatory)]$Lab, [switch]$End)
  $file = Get-ConformanceAwsStandInChildPath -ConformanceHome $Lab -Name 'nt-naming'
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return 'none' }
  $parts = @()
  try { $parts = @(([IO.File]::ReadAllText($file)).Trim() -split ' ') } catch { return 'unreadable' }
  if ($parts.Count -ne 2 -or $parts[0] -cnotmatch '\A[0-9]+\z' -or $parts[1] -cnotmatch '\A[0-9]+\z') { return 'unreadable' }
  $running = $false
  try {
    $child = [Diagnostics.Process]::GetProcessById([int]$parts[0])
    $null = $child.Handle
    try { $running = ($child.StartTime.ToFileTimeUtc() -eq [long]$parts[1] -and -not $child.HasExited) } catch { $running = $false }
    if ($running -and $End) { try { $child.Kill($true) } catch { } }
  } catch { $running = $false }
  if ($running) { 'running' } else { 'gone' }
}

# The problems with how long a create whose naming call has no answer took: about 10 seconds, and the call's whole process tree ended.
function Get-NtHangProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][double]$Seconds)
  $p = New-NtProblems
  if ($Seconds -lt 9 -or $Seconds -gt 40) { $p.Add("The command took $([int]$Seconds) seconds, not about 10") }
  switch (Get-NtChildState -Lab $Lab -End) {
    'none' { $p.Add('The stand-in never started its child process, so there was none to end') }
    'unreadable' { $p.Add('The child''s record is not a process ID and a start time') }
    'running' { $p.Add('The stand-in''s child process was still running after the command ended') }
  }
  return , $p
}

# --- A host on a listed platform ------------------------------------------------------------------------------------------

foreach ($arm in @(
    @{ Id = 'HN1'; Platform = 'linux/arm64'; List = @(); Say = 'whose entry names no platform' }
    @{ Id = 'HN2'; Platform = 'linux/amd64'; List = @('linux/amd64'); Say = 'whose entry names that platform alone' }
    @{ Id = 'HN3'; Platform = 'windows/amd64'; List = @('windows/amd64'); Say = 'whose entry names that platform alone' }
    @{ Id = 'HN4'; Platform = 'linux/amd64'; List = @('linux/arm64', 'linux/amd64'); Say = 'whose entry names that platform second' }
    @{ Id = 'HN5'; Platform = 'linux/arm64'; List = @('windows/amd64', 'linux/arm64'); Say = 'whose entry names that platform second' })) {
  $sub = $arm
  $plants = 'plants nt1-create-unnamed, nt4-always-first, nt5-arch-before-system, nt7-tag-missing'
  Use-PvLab -Name "$($sub.Id) ($named H8): A create that is ready on $($sub.Platform), for a project $($sub.Say), makes one call after the sign-in check's, which names the lease's host by hostname and sets the tag agentspace, says nothing and writes nothing more ($plants)" -Body {
    param($lab)
    Set-NtList -Lab $lab -Platforms $sub.List
    # A Windows host is asked at xl, a size that every version of the program has there (D206 G4b).
    $size = if ($sub.Platform -ceq 'windows/amd64') { 'xl' } else { 'm' }
    Set-NtHost -Lab $lab -Platform $sub.Platform -Size $size
    return , (Get-NtReadyProblems -Lab $lab -Platform $sub.Platform -Size $size -Calls @($script:NtCheck, (Get-NtNaming -Platform $sub.Platform)))
  }
}

foreach ($arm in @(
    @{ Id = 'HN6'; List = @('linux/arm64', 'linux/amd64'); Say = 'With a host on each of the two platforms its entry names, a create on each names that platform''s own instance, architect and architect-amd64' }
    @{ Id = 'HN7'; List = @('linux/arm64', 'windows/amd64', 'linux/amd64'); Say = 'With an entry of three platforms whose second has no host, a create on the first names architect and one on the third names architect-amd64' })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($named H8): $($sub.Say) (plants nt1-create-unnamed, nt4-always-first, nt5-arch-before-system, nt7-tag-missing)" -Body {
    param($lab)
    $instances = @{ 'linux/arm64' = $script:ConformanceInstanceId; 'linux/amd64' = $script:NtOtherInstanceId }
    Set-NtList -Lab $lab -Platforms $sub.List
    Set-NtTwoHosts -Lab $lab -Instances $instances
    $p = New-NtProblems
    foreach ($of in @(@{ Platform = 'linux/arm64'; Aws = 'nt' }, @{ Platform = 'linux/amd64'; Aws = 'nt-second' })) {
      $want = Get-NtNaming -Platform $of.Platform -InstanceId $instances[$of.Platform]
      foreach ($x in (Get-NtReadyProblems -Lab $lab -Platform $of.Platform -AwsName $of.Aws -Calls @($script:NtCheck, $want))) { $p.Add("On $($of.Platform): $x") }
    }
    return , $p
  }
}

# --- A host on an unlisted platform -----------------------------------------------------------------------------------------

foreach ($arm in @(
    @{ Id = 'HN8'; Say = 'With no project list'; Set = { param($l) } }
    @{ Id = 'HN9'; Say = 'With a project list that names another project alone'; Set = { param($l) Set-NtList -Lab $l -Name 'other' } }
    @{ Id = 'HN10'; Say = 'With an entry that names another platform alone'; Set = { param($l) Set-NtList -Lab $l -Platforms @('linux/amd64') } } )) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($named H8): $($sub.Say), a create that is ready makes the one call with both tags, including the hostname, and says nothing (plants nt1-create-unnamed, nt6-unlisted-named, nt7-tag-missing)" -Body {
    param($lab)
    & $sub.Set $lab
    Set-NtHost -Lab $lab
    return , (Get-NtReadyProblems -Lab $lab -Calls @($script:NtCheck, (Get-NtNaming)))
  }
}

Use-PvLab -Name "HN11 ($named H8): A damaged list fails placement on an existing host before any naming call" -Body {
  param($lab)
  Write-PvText -Lab $lab -Path (Get-PvProjectsPath $lab) -Text "This is not a project list.`n"
  Set-NtHost -Lab $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'nt'
  $run = Invoke-LpCreate -Lab $lab -Project $script:NtProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-PvInternalProblems -Run $run
  foreach ($x in (Get-NtCallProblems -Lab $lab -Name 'nt' -Want @($script:NtCheck))) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , $p
}

# --- The region ----------------------------------------------------------------------------------------------------

Use-PvLab -Name "HN12 ($named Y4; state.md#the-host-registry): For a host whose record says us-east-1, with us-east-2 the current region, the call goes to us-east-1 and the sign-in check's to us-east-2 (plants nt1-create-unnamed, nt5-arch-before-system, nt7-tag-missing, nt13-region-default)" -Body {
  param($lab)
  Set-NtList -Lab $lab
  Set-NtHost -Lab $lab -Region 'us-east-1'
  return , (Get-NtReadyProblems -Lab $lab -Calls @($script:NtCheck, (Get-NtNaming -Region 'us-east-1')))
}

# --- A call that fails ---------------------------------------------------------------------------------------------

$fails = 'lease-api.md#messages; D210 Y4'

foreach ($arm in @(
    @{ Id = 'HN13'; Answer = 'refused'; Say = 'AWS refuses, naming an instance and an account,' }
    @{ Id = 'HN14'; Answer = 'expired'; Say = 'fails for an expired sign-in' })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($fails): A create whose naming call $($sub.Say) is ready all the same: exit 0, the lease's document and record as ever, one call and no second try, and on stderr exactly the one line that says why, with no ID (plants nt1-create-unnamed, nt8-failure-fails-create, nt14-id-in-warning)" -Body {
    param($lab)
    Set-NtList -Lab $lab
    Set-NtHost -Lab $lab
    return , (Get-NtReadyProblems -Lab $lab -NameAnswer $sub.Answer -Why $sub.Answer -Calls @($script:NtCheck, (Get-NtNaming)))
  }
}

Use-PvLab -Name "HN15 ($fails; the 10-second bound): A create whose naming call does not end goes on after about 10 seconds: exit 0, the lease's document and record as ever, exactly the one line that says why, and the call's whole process tree ended (plants nt1-create-unnamed, nt8-failure-fails-create, nt11-no-bound, nt14-id-in-warning)" -Body {
  param($lab)
  Set-NtList -Lab $lab
  Set-NtHost -Lab $lab
  $p = Get-NtReadyProblems -Lab $lab -NameAnswer 'hang' -Why 'no-answer' -Calls @($script:NtCheck, (Get-NtNaming))
  foreach ($x in (Get-NtHangProblems -Lab $lab -Seconds $script:NtRun.Seconds)) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "HN16 ($fails): A ready record with no instance ID leaves the lease pending and starts a run without a naming call" -Body {
  param($lab)
  Set-NtList -Lab $lab
  Set-NtHost -Lab $lab -NoInstanceId
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'nt'
  $run = Invoke-LpCreate -Lab $lab -Project $script:NtProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:NtProject -Platform 'linux/arm64'
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:NtProject -Platform 'linux/arm64')) { $p.Add($x) }
  foreach ($x in (Get-NtCallProblems -Lab $lab -Name 'nt' -Want @($script:NtCheck))) { $p.Add($x) }
  return , $p
}

# --- The lease state lock ------------------------------------------------------------------------------------------

# Starts `agentspace lease <Arguments>` as a background job, a runspace of its own, with the check's ProxyCommand and the environment given.
function Start-NtCli {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [hashtable]$EnvVars = @{})
  $hp = $script:NtHarness
  $proxyCommand = $script:CcProxy
  @(1) | ForEach-Object -ThrottleLimit 1 -AsJob -Parallel {
    $harness = $using:hp
    . $harness
    $labObj = $using:Lab
    $argv = $using:Arguments
    $extra = $using:EnvVars
    $e = @{ AGENTSPACE_PROXY_COMMAND = $using:proxyCommand }
    foreach ($k in @($extra.Keys)) { $e[$k] = $extra[$k] }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD' -ConformanceHome $labObj -Arguments (@('lease') + $argv) -Environment $e -TimeoutSeconds 180
    [pscustomobject]@{ ExitCode = $r.ExitCode; Stdout = $r.Stdout; Stderr = $r.Stderr; TimedOut = $r.TimedOut; Seconds = $sw.Elapsed.TotalSeconds }
  }
}

Use-PvLab -Name "HN17 ($named Y4; state.md#the-lease-state-file): The lease state lock is free while the naming call waits: a release of another lease, begun once the call has started, is done before the call ends, and the create is then ready with its one line (plants nt1-create-unnamed, nt10-under-the-lock)" -Body {
  param($lab)
  $p = New-NtProblems
  Set-NtList -Lab $lab
  Set-NtHost -Lab $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $first = Invoke-LpCreate -Lab $lab -Project $script:NtProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  if ($first.ExitCode -ne 0 -or $first.Json -isnot [hashtable] -or $first.Json['state'] -cne 'ready') { throw "Setup: no ready lease was made: $(Format-CcRun $first)" }
  $other = [string]$first.Json['id']
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'nt' -NameAnswer 'hang'
  $job = Start-NtCli -Lab $lab -Arguments @('create', '--project', $script:NtProject, '--platform', 'linux/arm64', '--size', 'm') -EnvVars @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_PROVISION_CMD = $standIn.Path }
  try {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ((Get-NtChildState -Lab $lab) -cne 'running' -and $job.State -ne 'Completed' -and $sw.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 50 }
    if ((Get-NtChildState -Lab $lab) -cne 'running') { $p.Add('The naming call was never waiting') }
    else {
      # The release takes the lock, and makes no AWS call and no ssh connection. With the lock held through the call it would wait for it.
      $release = Invoke-PvLease -Lab $lab -Arguments @('release', $other) -StandIn $standIn
      $waiting = (Get-NtChildState -Lab $lab) -ceq 'running'
      foreach ($x in (Get-ConformanceSuccessProblems -Run $release)) { $p.Add("The release: $x") }
      if ($release.Json -is [hashtable] -and $release.Json['state'] -cne 'released') { $p.Add('The release did not release its lease') }
      if (-not $waiting) { $p.Add("The naming call had ended by the time the release was done, $([int]$release.Seconds) second(s) after it began: it waited for the lease state lock") }
    }
  } finally {
    $made = @(Receive-Job -Job $job -Wait -ErrorAction SilentlyContinue) | Select-Object -Last 1
    Remove-Job -Job $job -Force -ErrorAction SilentlyContinue
  }
  if ($null -eq $made) { $p.Add('The create gave no result'); return , $p }
  if ($made.TimedOut -or $made.ExitCode -ne 0) { $p.Add("The create's exit code is $($made.ExitCode), not 0") }
  $doc = ConvertFrom-CcJson $made.Stdout
  if ($doc -isnot [hashtable] -or $doc['state'] -cne 'ready') { $p.Add('The create is not ready') }
  if ($made.Stderr -cne (Get-CnCreateWarning -Why 'no-answer')) { $p.Add("The create did not say exactly the one line that the host could not be named: $(ConvertTo-ConformanceMasked $made.Stderr.Trim())") }
  foreach ($x in (Get-NtHangProblems -Lab $lab -Seconds $made.Seconds)) { $p.Add($x) }
  return , $p
}

# --- What makes no such call ---------------------------------------------------------------------------------------

$never = "$named Y4, which commands"
$control = 'no plant: a control, since no plant makes this command name a host'

Use-PvLab -Name "HN18 ($never): A create that is pending, on a ready host that no lease holds, makes the sign-in check's call alone (plant nt12-pending-named)" -Body {
  param($lab)
  Set-NtList -Lab $lab
  Set-NtHost -Lab $lab -NoHolder
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'nt'
  $run = Invoke-LpCreate -Lab $lab -Project $script:NtProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:NtProject -Platform 'linux/arm64'
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:NtProject -Platform 'linux/arm64')) { $p.Add($x) }
  foreach ($x in (Get-NtCallProblems -Lab $lab -Name 'nt' -Want @($script:NtCheck))) { $p.Add($x) }
  return , $p
}

Use-PvLab -Name "HN19 ($never): A held host recorded at l but measured at m refuses l without a naming call (plant nt12-pending-named)" -Body {
  param($lab)
  Set-NtList -Lab $lab
  Set-NtHost -Lab $lab -Size 'l'
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'nt' -MachineType 'c9g.xlarge'
  $run = Invoke-LpCreate -Lab $lab -Project $script:NtProject -Extra @('--size', 'l', '--platform', 'linux/arm64') -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-LpUnsatProblems -Run $run -Project $script:NtProject -Codes @('no_capacity') -Messages @((Get-LpSmallerMessage -Project $script:NtProject -Size 'l')) -Platform 'linux/arm64' -Size 'l'
  foreach ($x in (Get-NtCallProblems -Lab $lab -Name 'nt' -Want @($script:NtCheck))) { $p.Add($x) }
  return , $p
}

foreach ($arm in @(
    @{ Id = 'HN20'; Verb = 'renew'; State = 'ready'; Calls = @($script:NtCheck); Say = 'makes the sign-in check''s call alone' }
    @{ Id = 'HN21'; Verb = 'touch'; State = 'ready'; Calls = @($script:NtCheck); Say = 'makes the sign-in check''s call alone' }
    @{ Id = 'HN22'; Verb = 'release'; State = 'released'; Calls = @(); Say = 'makes no AWS call' }
    @{ Id = 'HN23'; Verb = 'get'; State = 'ready'; Calls = @(); Say = 'makes no AWS call' })) {
  $sub = $arm
  Use-PvLab -Name "$($sub.Id) ($never): A $($sub.Verb) of a ready lease $($sub.Say) ($control)" -Body {
    param($lab)
    # A renew and a touch of a ready Linux lease make one ssh connection (D172 K7).
    [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
    Set-NtList -Lab $lab
    Set-NtHost -Lab $lab
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $made = Invoke-LpCreate -Lab $lab -Project $script:NtProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
    if ($made.ExitCode -ne 0 -or $made.Json -isnot [hashtable] -or $made.Json['state'] -cne 'ready') { throw "Setup: no ready lease was made: $(Format-CcRun $made)" }
    $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'nt'
    $run = Invoke-PvLease -Lab $lab -Arguments @($sub.Verb, [string]$made.Json['id']) -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
    $p = Get-ConformanceSuccessProblems -Run $run
    if ($run.Json -is [hashtable] -and $run.Json['state'] -cne $sub.State) { $p.Add("The lease's state is not $($sub.State)") }
    foreach ($x in (Get-NtCallProblems -Lab $lab -Name 'nt' -Want $sub.Calls)) { $p.Add($x) }
    return , $p
  }
}

Exit-ConformanceRun
