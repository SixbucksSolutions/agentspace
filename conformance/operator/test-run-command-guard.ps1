#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the guard's reading of its lease horizons (E1.13-T01-S05, #0509; D195), run through the test
# seam (docs/operator.md, "The test seam"; "guard"): after the stops and the sends, the guard reads each sent
# command's result, and only a command AWS refused, at the send or in its result, fails that host's part. The other
# parts of #0509 are test-run-command-role.ps1's, and what the guard does besides is test-unmet-guard.ps1's.
#
# A build before #0509 reads no result: it fails every result line but those that expect no failure. A build of the
# story MUST pass every result line.
#
# What it does: each case seeds the host registry, the lease state file and the answers of the stand-in `aws` of
# host-guard-common.ps1, and runs `guard` once. A case makes the agentspace-run-command profile by writing a made-up
# AWS CLI settings file at the harness's AWS_CONFIG_FILE path in the throwaway home.
#
# The plants each result names are in docs/conformance.md, "E1.13-T01-S05's cases and plants".
#
# SAFETY. As test-unmet-guard.ps1: every run is made in a throwaway home with no CA, every program the guard can
# start is a stand-in, the AWS gate runs first, and every identifier is made up. A failure reason never quotes the
# program's output.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-run-command-guard.ps1
. (Join-Path $PSScriptRoot 'host-guard-common.ps1')

$ErrorActionPreference = 'Stop'
# AWS's own error name here ends in a word the lane's common run check takes for a crash, so the made-up words use the
# shorter name, which is a refusal by the same test. The crate's tests hold the longer one.
$denied = 'An error occurred (AccessDenied) when calling the SendCommand operation: conformance-marker-denied'
$profileName = 'agentspace-run-command'

Invoke-HostFile -FileName 'test-run-command-guard.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox
  $i1 = Get-GdId 1
  $g = 'operator.md#guard'
  $gPart = 'operator.md#a-hosts-part-that-fails'
  $gCalls = 'operator.md#calls-by-command'
  $settings = { New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path $fx.H.UserProfile 'no-aws')) | Out-Null
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path $fx.H.UserProfile 'no-aws\config')), "[profile $profileName]`nrole_arn = arn:aws:iam::000000000000:role/conformance-marker-role`nsource_profile = conformance-marker-source`n") }
  # A case's home is reused: the settings file of one case MUST NOT reach the next.
  $noSettings = { Remove-HomePath (Join-Path $fx.H.UserProfile 'no-aws\config') }
  $refused = { New-Step '{"Status":"Failed","StatusDetails":"AccessDenied","ResponseCode":-1,"StandardOutputContent":""}' }
  $running = { New-Step '{"Status":"InProgress","StatusDetails":"InProgress","StandardOutputContent":""}' }
  $read = { param([string]$Id) Get-CallPatchPoll $Id }
  # Two hosts running: swimcoach's, explained by a live lease, and alpha's, explained too unless -DueAlpha.
  $seed = { param([hashtable]$More, [switch]$DueAlpha, [switch]$Role)
    & $noSettings
    if ($Role) { & $settings }
    Set-HostsRecords @((New-BoxRecord $idBox), (New-HostRecord -Project 'alpha' -InstanceId $i1))
    $leases = @((New-GdLease swimcoach ready -Expires (Get-GdAhead 120)))
    if (-not $DueAlpha) { $leases += (New-GdLease alpha ready -Expires (Get-GdAhead 150)) }
    Set-GdLeases $leases
    Set-GdAws -Instance @((New-GdInstance -Id $idBox -Launch (Get-GdAgo 360)), (New-GdInstance -Id $i1 -Launch (Get-GdAgo 360))) -More $More
  }
  $failLine = { param([string]$Project, [string]$Id) "re:^agentspace: Host '$Project': Could not send the lease horizon to ${Id}: AWS refused it \(AccessDenied\)\. .+" }
  # The one failure line of a run, and its cause: without the profile it names the profile before the sign-in's command.
  $causeProblems = { param($Run, [string]$Id, [switch]$Role)
    $lines = @($Run.Stderr -split "`n" | Where-Object { $_ -ne '' })
    $mine = @($lines | Where-Object { $_.Contains("Could not send the lease horizon to ${Id}: AWS refused it (AccessDenied).") })
    if ($mine.Count -ne 1) { "Stderr holds $($mine.Count) lines saying AWS refused the horizon to the host, not 1"; return }
    $i = $mine[0].IndexOf($profileName, [StringComparison]::Ordinal)
    $j = $mine[0].IndexOf('aws login --remote', [StringComparison]::Ordinal)
    if ($Role) {
      if ($mine[0] -cnotmatch '(?i)role') { 'The cause does not name the role' }
    } elseif ($i -lt 0 -or $j -lt 0 -or $j -lt $i) { 'The cause does not name the profile and then aws login --remote' }
    if ($Run.Stderr.Contains('conformance-marker')) { 'Stderr holds the words of the CLI or of the settings file' }
  }
  $profileProblems = { param([switch]$Through)
    foreach ($c in (Get-AwsCalls)) {
      $isSend = $c.a[0] -ceq 'ssm' -and $c.a[1] -ceq 'send-command'
      $has = @($c.a) -ccontains '--profile'
      if ($isSend -and $Through -and -not (($c.a -join ' ').Contains("--output json --profile $profileName "))) { 'A send-command has no --profile agentspace-run-command right after --output json' }
      if ($has -and -not ($isSend -and $Through)) { "A call, $($c.a[0]) $($c.a[1]), holds --profile" }
    }
  }
  $sendRole = { param([string]$Id) , @('ssm', 'send-command', '--region', 'us-east-2', '--output', 'json', '--profile', $profileName, '--instance-ids', $Id, '--document-name', 'AWS-RunShellScript', '--comment', 'agentspace guard: lease horizon', '--parameters', 're:^commands=') }
  $describe = Get-GdCallDescribe @($idBox, $i1)

  Test-GuardCase -Name "${g}: a horizon refused in its result fails that host's part, after a due host has been stopped and every horizon sent: AWS refused it (AccessDenied) with the cause, logged failed step=horizon, exit 1 (plants rc4-result-not-refused, rc20-guard-reads-nothing, rc39-reads-before-stop)" -Expect @{
    Exit = 1
    StderrLines = @((Get-GdProgressStopping 'alpha' $i1), (& $failLine 'swimcoach' $idBox), 'agentspace: 1 of 2 hosts failed.')
    Calls = @($describe, (Get-CallStop $i1), (Get-GdCallSend $idBox), (& $read $idBox))
    Check = { param($run, $started)
      & $causeProblems $run $idBox
      & $profileProblems
      Get-GdLogProblems -Run $run -Started $started -Body @("re:^host=alpha stopped since=", "re:^host=swimcoach failed step=horizon reason=Could not send the lease horizon to ${idBox}: AWS refused it \(AccessDenied\)\.") } } -Setup {
    & $seed -DueAlpha -More @{ "ssm get-command-invocation $idBox" = @(& $refused) } }

  Test-GuardCase -Name "${gCalls}: through the profile the horizon's send carries it and the reading of its result does not, and a refusal names the role (plants rc1-no-profile, rc4-result-not-refused, rc20-guard-reads-nothing, rc21-guard-reads-per-send, rc37-read-carries-role)" -Expect @{
    Exit = 1
    Calls = @($describe, (& $sendRole $idBox), (& $sendRole $i1), (& $read $idBox), (& $read $i1))
    Check = { param($run, $started)
      & $causeProblems $run $idBox -Role
      & $profileProblems -Through } } -Setup {
    & $seed -Role -More @{ "ssm get-command-invocation $idBox" = @(& $refused) } }

  # A send's refusal says the CLI's own words and then the cause (D195 R4), not the words of a refusal read in a
  # result. The cause is compared whole, since a send not taken as refused prints the CLI's words with no cause.
  $cause = "This machine's AWS settings hold no $profileName profile, and making it is the lasting fix (README, Rules). Without it, AWS refuses commands from 12 hours after a sign-in, and ``aws login --remote`` ends that for now."
  $unsent = "Could not send the lease horizon to ${idBox}: $denied $cause"
  Test-GuardCase -Name "${gPart}: a horizon refused at its send fails that host's part with the CLI's words and then the cause, and its result is not read; the other host's is (plants rc7-send-not-refused, rc22-guard-send-as-before)" -Expect @{
    Exit = 1
    StderrLines = @((Get-GdHostFailure 'swimcoach' $unsent), 'agentspace: 1 of 2 hosts failed.')
    Calls = @($describe, (Get-GdCallSend $idBox), (Get-GdCallSend $i1), (& $read $i1))
    Check = { param($run, $started)
      Get-GdLogProblems -Run $run -Started $started -Body @('re:^host=swimcoach failed step=horizon reason=' + [regex]::Escape($unsent) + '$') } } -Setup {
    & $seed -More @{ "ssm send-command $idBox" = @(New-Step '' $denied 254) } }

  Test-GuardCase -Name "${gPart}: a result that cannot be read is no failure: nothing is printed or logged for it, and the run exits 0 (plant rc23-guard-failed-read-fails)" -Expect @{
    Exit = 0
    Stderr = (Join-Lines @((Get-GdClosing 2 2 0 0)))
    Calls = 'any'
    Check = { param($run, $started)
      Get-GdLogProblems -Run $run -Started $started -None
      if (@(Get-AwsCalls | Where-Object { $_.a[1] -ceq 'get-command-invocation' }).Count -lt 2) { 'Each sent command was not read at least once' } } } -Setup {
    & $seed -More @{ 'ssm get-command-invocation' = @(New-Step '' 'An error occurred (InvocationDoesNotExist) when calling the GetCommandInvocation operation: conformance-marker' 254) } }

  Test-GuardCase -Name "${gPart}: a command that ran and ended Failed, with StatusDetails Failed, is no failure of the guard (plant rc9-any-failed-refused)" -Expect @{
    Exit = 0
    Stderr = (Join-Lines @((Get-GdClosing 2 2 0 0)))
    Calls = @($describe, (Get-GdCallSend $idBox), (Get-GdCallSend $i1), (& $read $idBox), (& $read $i1))
    Check = { param($run, $started) Get-GdLogProblems -Run $run -Started $started -None } } -Setup {
    & $seed -More @{ 'ssm get-command-invocation' = @(New-Step '{"Status":"Failed","StatusDetails":"Failed","ResponseCode":1,"StandardOutputContent":""}') } }

  Test-GuardCase -Name "${gPart}: a send that answers no CommandId was still sent: nothing is read for it and it is no failure (plant rc24-guard-no-id-fails)" -Expect @{
    Exit = 0
    Stderr = (Join-Lines @((Get-GdClosing 2 2 0 0)))
    Calls = @($describe, (Get-GdCallSend $idBox), (Get-GdCallSend $i1), (& $read $i1))
    Check = { param($run, $started) Get-GdLogProblems -Run $run -Started $started -None } } -Setup {
    & $seed -More @{ "ssm send-command $idBox" = @(New-Step '{}') } }

  Test-GuardCase -Name "${g}: a result not finished at the first round is read again, and a refusal found then fails the host's part (plants rc4-result-not-refused, rc25-guard-one-round)" -Expect @{
    Exit = 1
    Calls = @($describe, (Get-GdCallSend $idBox), (Get-GdCallSend $i1), (& $read $idBox), (& $read $i1), (& $read $idBox))
    Check = { param($run, $started) & $causeProblems $run $idBox } } -Setup {
    & $seed -More @{ "ssm get-command-invocation $idBox" = @((& $running), (& $refused)) } }

  # The pass has 20 seconds in all, in rounds a second apart: the unfinished command is read about 20 times at most,
  # and fewer when the stand-in is slow. A guard with no bound never ends, and the case's own limit fails it.
  Test-GuardCase -Name "${g}: a result that is never finished ends the pass after its 20 seconds, with no failure for that host, and the other host's refusal still counts (plants rc4-result-not-refused, rc26-guard-no-bound)" -Timeout 100 -Expect @{
    Exit = 1
    StderrLines = @((& $failLine 'alpha' $i1), 'agentspace: 1 of 2 hosts failed.')
    Calls = 'any'
    Check = { param($run, $started)
      & $causeProblems $run $i1
      $reads = @(Get-AwsCalls | Where-Object { $_.a[1] -ceq 'get-command-invocation' -and ($_.a -contains $idBox) }).Count
      if ($reads -lt 2) { "The unfinished command was read $reads times, not again in a later round" }
      if ($reads -gt 25) { "The unfinished command was read $reads times, more than 20 seconds of rounds allow" }
      if (@(Get-AwsCalls | Where-Object { $_.a[1] -ceq 'get-command-invocation' -and ($_.a -contains $i1) }).Count -ne 1) { 'The finished command was not read exactly once' }
      if ($run.Stderr.Contains("horizon to ${idBox}:")) { 'The host whose result never finished was failed' } } } -Setup {
    & $seed -More @{ "ssm get-command-invocation $idBox" = @(& $running); "ssm get-command-invocation $i1" = @(& $refused) } }
}
Exit-ConformanceRun
