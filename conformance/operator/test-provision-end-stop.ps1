#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the stop at a provisioning run's end (docs/operator.md, "provision" and "down";
# docs/state.md, "The release log"; D252 A9; docs/conformance.md, "E1.20-T01-S04's cases and plants"). Card #0681
# (#0603). When a run has ended and let its provision.lock go, the operator does what `down -Unleased` does: it stops
# the host when no live lease of the project on the host's platform wants it, whether the run succeeded or not.
#
# What it does: each case makes its own throwaway home with the stand-ins of
# conformance/operator/host-provision-common.ps1 for `aws`, `ssh`, `scp` and `go`, seeds a host registry and a lease
# state file, and runs `provision -Host <project> -Platform <platform>`. It judges the calls, with whether the host's
# provision.lock and the lease state lock were held when each arrived, the exit code, stderr, and release.log in the
# case's state folder by its bytes. A build older than E1.20-T01-S04's makes no stop and writes no line, so every
# case but E8 is expected to FAIL against it.
#
# Cases (one result line for each, with its plant tags):
#   E1  A run that succeeds with no live lease, on linux/arm64, linux/amd64 and windows/amd64: exactly one
#       `ec2 stop-instances`, the run's last call, with provision.lock held and the lease state lock free; exit 0; the
#       two progress lines last on stderr; release.log gains the one line `stop accepted`. With -Quiet the stop is made
#       and neither progress line is printed.
#   E2  A run that fails with no live lease (at its deploy, and at its set-up): the same stop, and the exit code and
#       stderr of the run as they are without it. "Without it" is the same run in the same home with no lease state
#       file, where nothing is stopped and nothing of the stop is printed after a failed run.
#   E3  A live `ready` lease of the host: no stop, no line in release.log (that is every normal start), and nothing of
#       it on stderr.
#   E4  A `pending` lease the run could not make ready, after a run that ended well and after one that failed: no stop
#       and no line.
#   E5  A lease released while the run goes on: the host is stopped at the run's end. One released at that moment
#       while another lease of the project on the platform lives: no stop and no line.
#   E6  Leases of another project and of other platforms alone: the stop is made.
#   E7  A stop that AWS refuses. After a run that succeeded: exit 0 and the one line on stderr, under -Quiet too.
#       After a run that failed: the run's own exit code and stderr alone. release.log says `stop failed` both times.
#   E8  A refused run of a project that is not listed and has no record: no call, no release.log.
#   E9  A missing lease state file: no stop, `stop failed` in release.log and the one line on stderr, exit 0.
#
# The plants, one edit each of the operator. A result line carries the ids of those it MUST fail on:
#   ne1-before-lock-free   The stop is tried while the run still holds its provision.lock.
#   ne2-live-stopped       A live `ready` lease no longer holds the stop back.
#   ne3-pending-stopped    A `pending` lease no longer holds the stop back.
#   ne4-exit-changed       The stop's result takes the place of the run's own.
#   ne5-order-swapped      A live lease was read, and the lease state lock is let go before the provision.lock (D253
#                          S04's order). **No case here fails on it:** the time between the two releases is too short
#                          for a check outside the program to meet. The operator crate's test of the order shows it.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, stand-ins for every program
# outside agentspace, made-up instance and lease IDs. Every write and delete goes through Assert-ConformancePath
# (Write-HpFile, Set-HpLeases, Remove-HpPath). A case ends no process. A failure reason never quotes a path or the
# program's output.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-provision-end-stop.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$released = '2026-11-21T00:10:00Z'
$idA = '11111111-1111-4111-8111-111111111111'
$idB = '22222222-2222-4222-8222-222222222222'
$idC = '33333333-3333-4333-8333-333333333333'
# What a person reads of a stop, or of one that was not made: none of it may be there where the case says so.
$stopWords = 'No lease is live|Stopping |stopped nothing|was not stopped after its run'
$refused = 'An error occurred (UnauthorizedOperation) when calling the StopInstances operation: You are not authorized to perform this operation.'
$notStopped = "agentspace: The host was not stopped after its run: $refused"

# ---- The hosts of the three platforms ----------------------------------------------------------------------
function Get-EsHostName([string]$Platform) { if ($Platform -ceq 'linux/arm64') { 'agentspace' } else { 'agentspace.' + $Platform.Replace('/', '-') } }
function Get-EsStack([string]$Platform) {
  if ($Platform -ceq 'linux/arm64') { 'agentspace-host-agentspace' } else { 'agentspace-' + $Platform.Replace('/', '-') + '-host-agentspace' }
}
function Get-EsType([string]$Platform) { switch -CaseSensitive ($Platform) { 'linux/arm64' { 'm9g.xlarge' } 'linux/amd64' { 'c8a.xlarge' } default { 'm8a.4xlarge' } } }
# A `ready` record with no fingerprint, so that the run is a full one.
function New-EsRecord([string]$Platform) {
  $member = if ($Platform -cne 'linux/arm64') { '"platform":"' + $Platform + '",' } else { '' }
  '{"project":"agentspace",' + $member + '"stack":"' + (Get-EsStack $Platform) + '","state":"ready","instance_id":"' + $script:HpHostId + '","instance_type":"' + (Get-EsType $Platform) + '","last_attempt_at":"2026-01-01T00:00:00Z"}'
}
function Get-EsAws([string]$Platform) {
  $describe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ InstanceId = $script:HpHostId; InstanceType = (Get-EsType $Platform); State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = @{ AvailabilityZone = 'us-east-2a' } }) }) })
  @{
    'cloudformation describe-stacks' = @((New-HpStack (Get-EsStack $Platform) 'UPDATE_COMPLETE' $script:HpHostId (Get-EsType $Platform)))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'         = @($describe)
  }
}

# ---- Leases ------------------------------------------------------------------------------------------------
function New-EsLease {
  param([string]$Id, [ValidateSet('pending', 'ready', 'released')][string]$State, [string]$Project = 'agentspace', [string]$Platform = 'linux/arm64', [string]$Size = 'm')
  $r = New-HpLeaseRecord -Id $Id -Project $Project -State $State
  $r['platform'] = $Platform
  $r['size'] = $Size
  if ($Platform -ceq 'windows/amd64') { $r['profile'] = 'agent-windows'; $r['size'] = 'xl' }
  if ($State -ceq 'released') { $r['released_at'] = $released }
  if ($State -ceq 'ready') {
    $r['expires_at'] = [DateTime]::UtcNow.AddMinutes(60).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
    $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-$($Id.Substring(0, 8))"; user = $(if ($Platform -ceq 'windows/amd64') { 'agent' } else { 'ubuntu' }) }
  }
  $r
}
# A record the program cannot read would fail a case for the check's own mistake, so the file is checked first.
function Set-EsLeases($H, $Records = @()) {
  Set-HpLeases $H @($Records)
  if (-not (Test-ConformanceSchema -Json ([IO.File]::ReadAllText((Get-HpLeasesFile $H))) -Schema 'state/leases.state.schema.json')) { throw 'The seeded lease state file does not validate against its schema.' }
}

# ---- A case's home -----------------------------------------------------------------------------------------
# Writes the scenario again, which forgets the calls of the run before. -Aws replaces answers by their key.
function Set-EsScenario {
  param($H, $S, [string]$Platform = 'linux/arm64', [hashtable]$Aws = @{}, $Rules = @())
  $answers = Get-EsAws $Platform
  foreach ($k in $Aws.Keys) { $answers[$k] = $Aws[$k] }
  $scenario = @{ aws = $answers; rules = @($Rules); locks = @{ leases = (Join-Path $H.StateDir 'leases.lock') } }
  if ($Platform -ceq 'windows/amd64') { $scenario['zone'] = $script:HpWindowsZone }
  Set-HpScenario -H $H -S $S -LockProject (Get-EsHostName $Platform) -Scenario $scenario
}
# The registry with the host's record, the state folder, and the lease state file unless -NoLeaseFile.
function Initialize-EsHome {
  param($H, $S, [string]$Platform = 'linux/arm64', $Leases = @(), [hashtable]$Aws = @{}, $Rules = @(), [switch]$NoLeaseFile)
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-EsRecord $Platform)))
  New-HpClaudeMd $H
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path $H.StateDir) | Out-Null
  if (-not $NoLeaseFile) { Set-EsLeases $H $Leases }
  Set-EsScenario -H $H -S $S -Platform $Platform -Aws $Aws -Rules $Rules
}
function Get-EsArgs([string]$Platform = 'linux/arm64', [string[]]$Also = @()) { @('provision', '-Host', 'agentspace', '-Platform', $Platform) + $Also }
function Invoke-EsRun($H, $S, [string]$Platform = 'linux/arm64', [string[]]$Also = @()) {
  $extra = @{}
  if ($Platform -ceq 'windows/amd64') { $extra['AGENTSPACE_TIMEZONE'] = $script:HpWindowsZone }
  Invoke-HpOperator -H $H -S $S -Arguments (Get-EsArgs $Platform $Also) -Extra $extra -Timeout 300
}
function Get-EsLogPath($H) { Join-Path $H.StateDir 'release.log' }

# ---- What is judged ----------------------------------------------------------------------------------------
function Get-EsStops($Calls) { @($Calls | Where-Object { $_['kind'] -ceq 'aws' -and (@($_['a'])[0..1] -join ' ') -ceq 'ec2 stop-instances' }) }
# The one stop of a run: asked once, the run's last call, of the host's instance, with the host's provision.lock held
# and the lease state lock free.
function Add-EsStopMade($Problems, $Calls) {
  $all = @($Calls)
  $stops = @(Get-EsStops $all)
  if ($stops.Count -ne 1) { $Problems.Add("There were $($stops.Count) ec2 stop-instances calls, not 1"); return }
  $stop = $stops[0]
  if ([int]$stop['n'] -ne [int]$all[$all.Count - 1]['n']) { $Problems.Add('The stop was not the run''s last call') }
  if ((@($stop['a']) -join ' ') -cne "ec2 stop-instances --region us-east-2 --output json --instance-ids $($script:HpHostId)") { $Problems.Add('The stop is not the one call down makes, of the host''s instance') }
  if ($stop['lockHeld'] -ne $true) { $Problems.Add('The host''s provision.lock was not held when the stop was asked') }
  if ($stop['locks']['leases'] -eq $true) { $Problems.Add('The lease state lock was held when the stop was asked') }
}
function Add-EsNoStop($Problems, $Calls) {
  $n = @(Get-EsStops $Calls).Count
  if ($n -ne 0) { $Problems.Add("There were $n ec2 stop-instances calls, not none") }
}
# release.log is exactly one line, `<UTC time> host=<host name> <text>`, with one LF and no CR or byte order mark.
# -Want is the text exactly, or -Match a pattern for it.
function Add-EsLogProblems {
  param($Problems, $H, [string]$HostName, [string]$Want = '', [string]$Match = '')
  $bytes = Get-HpFileBytes (Get-EsLogPath $H)
  if ($null -eq $bytes) { $Problems.Add('release.log was not written'); return }
  if ($bytes -contains 13) { $Problems.Add('release.log holds a carriage return') }
  if ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) { $Problems.Add('release.log starts with a byte order mark') }
  $text = [Text.UTF8Encoding]::new($false).GetString($bytes)
  if (-not $text.EndsWith("`n", [StringComparison]::Ordinal)) { $Problems.Add('release.log does not end in a line feed'); return }
  $lines = @($text.Substring(0, $text.Length - 1) -split "`n")
  if ($lines.Count -ne 1) { $Problems.Add("release.log holds $($lines.Count) lines, not 1"); return }
  $m = [regex]::Match($lines[0], '\A[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z host=' + [regex]::Escape($HostName) + ' (?<text>.*)\z')
  if (-not $m.Success) { $Problems.Add("The line of release.log is not <time> host=$HostName <text>"); return }
  $got = $m.Groups['text'].Value
  if ($Want -and $got -cne $Want) { $Problems.Add("The line of release.log does not say: $Want") }
  if ($Match -and $got -cnotmatch $Match) { $Problems.Add('The text of the line of release.log is not the one this end has') }
}
# A run's end that a live lease holds back writes no line.
function Add-EsNoLogProblems($Problems, $H) {
  if (Test-Path -LiteralPath (Get-EsLogPath $H)) { $Problems.Add('release.log was written') }
}
function Add-EsQuietStopProblems($Problems, [string]$Stderr) {
  if ($Stderr -cmatch $script:stopWords) { $Problems.Add('Stderr says something of the stop, or of one not made') }
}
# The two progress lines of a stop that is made, together and in this order. Gives the lines without them.
function Split-EsStopLines($Problems, [string]$Stderr, [string]$HostName) {
  $lines = (Get-HpLines $Stderr)
  $first = "No lease is live for '$HostName', so it is stopped."
  $second = "Stopping $($script:HpHostId)."
  $at = [Array]::IndexOf([string[]]$lines, $first)
  if ($at -lt 0 -or $at + 1 -ge $lines.Count -or $lines[$at + 1] -cne $second) {
    $Problems.Add("Stderr does not have ""$first"" and then ""Stopping <id>.""")
    return , @($lines)
  }
  , @(for ($i = 0; $i -lt $lines.Count; $i++) { if ($i -ne $at -and $i -ne $at + 1) { $lines[$i] } })
}
# A failed run's stderr, in a form two runs of the same scenario share.
function Get-EsComparable($Lines) { (@($Lines) -join "`n") -replace '\b\d+ seconds?\b', '<n> seconds' -replace 'seconds=\d+', 'seconds=<n>' }

# ============ E1: a run that succeeds, with no live lease ============
foreach ($platform in 'linux/arm64', 'linux/amd64', 'windows/amd64') {
  $plat = $platform
  $name = "${sec}: E1: a $plat run that succeeds with no live lease asks one stop, as its last call, with provision.lock held and the lease state lock free, says so in two lines and logs stop accepted (plant ne1-before-lock-free)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $hostName = Get-EsHostName $plat
    Initialize-EsHome -H $h -S $s -Platform $plat
    $r = Invoke-EsRun $h $s $plat
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-EsStopMade $p $calls
    $rest = Split-EsStopLines $p $r.Stderr $hostName
    $all = (Get-HpLines $r.Stderr)
    if ($all.Count -lt 2 -or $all[-1] -cne "Stopping $($script:HpHostId)." -or $all[-2] -cne "No lease is live for '$hostName', so it is stopped.") { $p.Add('The two lines of the stop are not the last of stderr') }
    if (($rest -join "`n") -cmatch $stopWords) { $p.Add('Stderr says more of the stop than the two lines') }
    Add-EsLogProblems $p $h $hostName -Want 'stop accepted'
    Write-HpProblems $name $p
  }
}
$name = "${sec}: E1: with -Quiet the stop is made and logged, and neither progress line of it is printed (plant ne1-before-lock-free)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s
  $r = Invoke-EsRun $h $s -Also @('-Quiet')
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-EsStopMade $p @(Get-HpCalls $s)
  Add-EsQuietStopProblems $p $r.Stderr
  Add-EsLogProblems $p $h 'agentspace' -Want 'stop accepted'
  Write-HpProblems $name $p
}

# ============ E2: a run that fails, with no live lease ============
$failures = @(
  @{ N = 'at its deploy'; Aws = @{ 'cloudformation deploy' = @((New-HpStep '' '' 255)) }; Rules = @() },
  @{ N = 'at a step of its set-up'; Aws = @{}; Rules = @(@{ kind = 'ssh'; class = 'setup'; lines = @(Get-HpSetupLines -FailAt 'install') }) }
)
foreach ($arm in $failures) {
  $fa = $arm
  $name = "${sec}: E2: a run that fails $($fa.N) with no live lease stops the host, and keeps the exit code and stderr it has without the stop (plant ne1-before-lock-free)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    # Without the stop: no lease state file, so nothing is stopped, and after a failed run nothing is printed of it.
    Initialize-EsHome -H $h -S $s -Aws $fa.Aws -Rules $fa.Rules -NoLeaseFile
    $without = Invoke-EsRun $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $without 1
    Add-EsNoStop $p @(Get-HpCalls $s)
    Add-EsQuietStopProblems $p $without.Stderr
    Remove-HpPath -H $h -Path (Get-EsLogPath $h)
    # The registry as it was, with a lease state file that holds no lease.
    Initialize-EsHome -H $h -S $s -Aws $fa.Aws -Rules $fa.Rules
    $r = Invoke-EsRun $h $s
    Add-HpRunProblems $p $r 1
    Add-EsStopMade $p @(Get-HpCalls $s)
    $rest = Split-EsStopLines $p $r.Stderr 'agentspace'
    if ((Get-EsComparable $rest) -cne (Get-EsComparable (Get-HpLines $without.Stderr))) { $p.Add('Stderr, less the two lines of the stop, is not the stderr of the run without the stop') }
    Add-EsLogProblems $p $h 'agentspace' -Want 'stop accepted'
    Write-HpProblems $name $p
  }
}

# ============ E3: a live ready lease ============
$name = "${sec}: E3: a live ready lease of the host: no stop, no line in release.log, and stderr says nothing of it (plant ne2-live-stopped)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s -Leases @((New-EsLease $idA 'ready'))
  $r = Invoke-EsRun $h $s
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-EsNoStop $p @(Get-HpCalls $s)
  Add-EsQuietStopProblems $p $r.Stderr
  Add-EsNoLogProblems $p $h
  Write-HpProblems $name $p
}

# ============ E4: a pending lease the run could not make ready ============
$name = "${sec}: E4: a pending lease left for a later run, of a size the host does not meet: no stop (plant ne3-pending-stopped)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s -Leases @((New-EsLease $idA 'pending' -Size 'l'))
  $r = Invoke-EsRun $h $s
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  $left = @((Read-HpLog $h 'agentspace').Lines | Where-Object { $_.Step -ceq 'place' -and $_.Outcome -ceq 'left' })
  if ($left.Count -ne 1) { $p.Add('The run did not leave the lease pending, so the case shows nothing') }
  Add-EsNoStop $p @(Get-HpCalls $s)
  Add-EsQuietStopProblems $p $r.Stderr
  Add-EsNoLogProblems $p $h
  Write-HpProblems $name $p
}
$name = "${sec}: E4: a pending lease of a run that failed: no stop (plant ne3-pending-stopped)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s -Leases @((New-EsLease $idA 'pending')) -Rules @($failures[1].Rules)
  $r = Invoke-EsRun $h $s
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  Add-EsNoStop $p @(Get-HpCalls $s)
  Add-EsQuietStopProblems $p $r.Stderr
  Add-EsNoLogProblems $p $h
  Write-HpProblems $name $p
}

# ============ E5: a lease released while the run goes on ============
# The run is held at its set-up, its last part that calls a stand-in, and the lease state file is changed as a
# release leaves it: the released lease's own `down -Unleased` would meet the run's provision.lock and stop nothing.
function Invoke-EsReleaseMidRun {
  param($H, $S, $Before, $After)
  Initialize-EsHome -H $H -S $S -Leases $Before -Rules @(@{ kind = 'ssh'; class = 'setup'; hook = 'boot' })
  $job = Start-HpOperatorJob -H $H -S $S -Arguments (Get-EsArgs)
  $reached = Wait-HpHook -S $S -Name 'boot' -Job $job
  try { if ($reached) { Set-EsLeases $H $After } }
  finally { if ($reached) { Release-HpHook -H $H -S $S -Name 'boot' } }
  [pscustomobject]@{ Reached = $reached; Run = (Wait-HpOperatorJob $job) }
}
$name = "${sec}: E5: the one pending lease is released while the run goes on: the host is stopped at the run's end (plant ne1-before-lock-free)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  $o = Invoke-EsReleaseMidRun $h $s -Before @((New-EsLease $idA 'pending')) -After @((New-EsLease $idA 'released'))
  $p = New-HpProblems
  if (-not $o.Reached) { $p.Add('The run never reached its set-up, so the release was not made during it') }
  Add-HpRunProblems $p $o.Run 0
  Add-EsStopMade $p @(Get-HpCalls $s)
  $null = Split-EsStopLines $p $o.Run.Stderr 'agentspace'
  Add-EsLogProblems $p $h 'agentspace' -Want 'stop accepted'
  Write-HpProblems $name $p
}
$name = "${sec}: E5: a lease is released while the run goes on and another ready lease of the project on the platform lives: no stop (plant ne2-live-stopped)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  $other = New-EsLease $idB 'ready'
  $o = Invoke-EsReleaseMidRun $h $s -Before @((New-EsLease $idA 'pending'), $other) -After @((New-EsLease $idA 'released'), $other)
  $p = New-HpProblems
  if (-not $o.Reached) { $p.Add('The run never reached its set-up, so the release was not made during it') }
  Add-HpRunProblems $p $o.Run 0
  Add-EsNoStop $p @(Get-HpCalls $s)
  Add-EsQuietStopProblems $p $o.Run.Stderr
  Add-EsNoLogProblems $p $h
  Write-HpProblems $name $p
}

# ============ E6: leases that are not this host's ============
$name = "${sec}: E6: live leases of another project, and of the project on other platforms, do not hold the stop back (plant ne1-before-lock-free)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s -Leases @(
    (New-EsLease $idA 'ready' -Project 'bravo'),
    (New-EsLease $idB 'pending' -Platform 'linux/amd64'),
    (New-EsLease $idC 'ready' -Platform 'windows/amd64'))
  $r = Invoke-EsRun $h $s
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-EsStopMade $p @(Get-HpCalls $s)
  $null = Split-EsStopLines $p $r.Stderr 'agentspace'
  Add-EsLogProblems $p $h 'agentspace' -Want 'stop accepted'
  Write-HpProblems $name $p
}

# ============ E7: a stop that AWS refuses ============
$stopRefused = @{ 'ec2 stop-instances' = @((New-HpStep '' $refused 254)) }
foreach ($quiet in $false, $true) {
  $q = $quiet
  $how = if ($q) { ' with -Quiet' } else { '' }
  $name = "${sec}: E7: a stop refused after a run that succeeded$how is exit 0, one line on stderr and stop failed in release.log (plants ne1-before-lock-free, ne4-exit-changed)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-EsHome -H $h -S $s -Aws $stopRefused
    $r = Invoke-EsRun $h $s -Also @(if ($q) { '-Quiet' })
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-EsStopMade $p @(Get-HpCalls $s)
    $lines = (Get-HpLines $r.Stderr)
    if (@($lines | Where-Object { $_ -ceq $notStopped }).Count -ne 1) { $p.Add('Stderr does not hold, once, "agentspace: The host was not stopped after its run: <the refusal without its prefix>"') }
    if (@($lines | Where-Object { $_ -cne $notStopped -and $_ -cmatch $stopWords }).Count -ne 0) { $p.Add('Stderr says more of the stop than the one line') }
    Add-EsLogProblems $p $h 'agentspace' -Want "stop failed reason=$refused"
    Write-HpProblems $name $p
  }
}
$name = "${sec}: E7: a stop refused after a run that failed leaves the run's exit code and stderr alone, and release.log says stop failed (plant ne1-before-lock-free)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s -Aws $stopRefused -Rules @($failures[1].Rules) -NoLeaseFile
  $without = Invoke-EsRun $h $s
  $p = New-HpProblems
  Add-HpRunProblems $p $without 1
  Remove-HpPath -H $h -Path (Get-EsLogPath $h)
  Initialize-EsHome -H $h -S $s -Aws $stopRefused -Rules @($failures[1].Rules)
  $r = Invoke-EsRun $h $s
  Add-HpRunProblems $p $r 1
  Add-EsStopMade $p @(Get-HpCalls $s)
  if ((Get-EsComparable (Get-HpLines $r.Stderr)) -cne (Get-EsComparable (Get-HpLines $without.Stderr))) { $p.Add('Stderr is not the stderr of the run without the stop') }
  Add-EsLogProblems $p $h 'agentspace' -Want "stop failed reason=$refused"
  Write-HpProblems $name $p
}

# ============ E8: a refused run of a project that is not listed ============
$name = "${sec}: E8: a refused run of a project that is not listed and has no record makes no call and writes no release.log (no plant: the run ends before there is a host to stop)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'charlie', '-Platform', 'linux/arm64') -Timeout 120
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  if ($r.Stderr -cnotmatch '\Aagentspace: Project ''charlie'' has no host and is not in .+, so no host is made for it\.\n\z') { $p.Add('Stderr is not the one line of the refusal') }
  if (@(Get-HpCalls $s).Count -ne 0) { $p.Add('A program was started') }
  if (Test-Path -LiteralPath (Get-EsLogPath $h)) { $p.Add('release.log was written') }
  Write-HpProblems $name $p
}

# ============ E9: a missing lease state file ============
$name = "${sec}: E9: with no lease state file nothing is stopped, release.log says stop failed, and a run that succeeded says so in one line and is exit 0 (plants ne1-before-lock-free, ne4-exit-changed)"
Invoke-HpInHome -Name $name -Body {
  param($h, $s)
  Initialize-EsHome -H $h -S $s -NoLeaseFile
  $r = Invoke-EsRun $h $s
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-EsNoStop $p @(Get-HpCalls $s)
  $said = @((Get-HpLines $r.Stderr) | Where-Object { $_ -cmatch $stopWords })
  if ($said.Count -ne 1 -or $said[0] -cnotmatch '\Aagentspace: The host was not stopped after its run: The lease state file .+\\leases\.json cannot be read: the file does not exist\.\z') { $p.Add('Stderr does not say, in the one line, that the host was not stopped since the lease state file is not there') }
  Add-EsLogProblems $p $h 'agentspace' -Match '\Astop failed reason=The lease state file .+\\leases\.json cannot be read: the file does not exist\.\z'
  Write-HpProblems $name $p
}

Exit-ConformanceRun
