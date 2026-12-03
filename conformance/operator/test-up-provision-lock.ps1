#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of O1 (D138; card #0342; story #0348, E1.2-T01-S03): `up` tries its host's
# provision.lock without waiting before it starts a stopped host (docs/operator.md, "up"; "Starting a
# host and waiting for it"). Held, it starts nothing, prints exactly
#   agentspace: A provisioning run or resize for '<project>' is under way; the host was not started.
# on stderr and exits 1. Free, it goes on as before and holds nothing. A running host is unchanged. The
# lock is tried in BOTH `up`s, `agentspace-operator up` and the ProxyCommand's own `up`
# (agentspace-ssh-proxy), and never in the shared start-and-wait step, since a provisioning run's own
# start runs there under the lock it holds (the architect's sweep before v1.2-T01, 2026-12-03). The
# provisioning run's own start is shown by test-provision-start-under-lock.ps1.
#
# What it does: the cases run the program under test in a throwaway home with stand-ins for `aws`, `ssh`
# and `scp` that log every call, and the call's view of which provision.lock files were held at that
# moment (conformance/operator/host-commands-common.ps1). A case that needs the lock held holds it with
# the check's own handle, open with no sharing, as a run does, and lets it go before the next case.
#
# Cases, once for `agentspace-operator up` (every one) and once for the ProxyCommand (the same table):
#   1. A stopped or stopping host, lock held (operator.md, up, step 1a): exit 1, nothing on stdout, exactly
#      the one message on stderr, one `ec2 describe-instances` and no other AWS call (no `ec2
#      start-instances`, no `ec2 wait`, no Session Manager call), no ssh or scp, hosts.json byte for byte
#      as it was, and the lock still held by the case. For the operator: with -Host <project>, with
#      -Alias, with -Quiet, not nested, and for -Host swimcoach, a host like any other (D128). A lock that cannot be tried, a folder at its path, is `agentspace: Cannot take
#      <path>: <error>.`, exit 1, nothing started.
#   2. A stopped host, lock free, the file missing or present: the host is started and waited for as
#      today, and no call finds the lock held, so `up` holds nothing, and it is free after the run; the
#      try creates neither the lock file nor the host's folder.
#   3. A running host, lock held: no start, success as before, the calls as before.
#   4. A stopped host, ANOTHER project's lock held: started as today (the lock is the host's own).
#
# Run by the ProxyCommand, the held-lock message is printed exactly, as it names no backend, with or
# without AGENTSPACE_DIAGNOSTIC (operator.md, up, step 1a); a lock that cannot be tried is the caller's
# "Could not reach the host" line. Each ProxyCommand case checks exit 1, nothing on stdout, no start and no
# tunnel for a refusal.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential; before any program that can reach AWS starts, the check confirms that
# `aws sts get-caller-identity` fails under that environment, and reports SKIPPED if it does not. Every
# instance ID is made up. A failure reason names what differs from the spec and never quotes the
# program's output.
#
# The programs under test are the ones AGENTSPACE_OPERATOR_CMD and AGENTSPACE_SSH_PROXY_CMD name; unset,
# each takes its default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under
# test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-up-provision-lock.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'

# The refusal's line for a project, as D138's O1 gives it.
function Get-HeldMessage([string]$Project) { "agentspace: A provisioning run or resize for '$Project' is under way; the host was not started." }
$couldNotReach = 'agentspace: Could not reach the host. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to see why.'

Invoke-HostFile -FileName 'test-up-provision-lock.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox; $idA = $script:IdA
  $zone = 'America/New_York'
  $sec = 'operator.md#up'
  $cmdId = 'c0ffee00-1111-4222-8333-abcdefabcdef'
  # The Session Manager patch check's answers for a host's instance, as the stopped-host cases of
  # test-unmet-host-commands-up.ps1 give them.
  function Get-PatchAnswers([string]$Id) {
    @{
      "ssm describe-instance-information $Id" = @(New-Step (New-SsmDoc -Id $Id))
      "ssm send-command $Id" = @(New-Step (ConvertTo-Json -Compress -InputObject @{ Command = @{ CommandId = $cmdId } }))
      "ssm get-command-invocation $Id" = @(New-Step (ConvertTo-Json -Compress -InputObject @{ Status = 'Success'; StandardOutputContent = "patched`n" }))
    }
  }
  # The calls of `up` on a stopped host, as today.
  function Get-StartCalls([string]$Id) {
    @((Get-CallDescribe $Id), (Get-CallStart $Id), (Get-CallSsm $Id),
      @('ssm', 'send-command', '--region', 'us-east-2', '--output', 'json', '--instance-ids', $Id, '--document-name', 'AWS-RunShellScript', '--comment', 'agentspace up: patch check', '--parameters', 're:^commands='),
      "ssm get-command-invocation --region us-east-2 --output json --command-id $cmdId --instance-id $Id")
  }
  # Which host, and in what state: the setups of a case. `agentspace`'s record holds $idA; swimcoach's holds $idBox.
  function Set-Hosts([string]$Project, [string]$State) {
    Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -InstanceId $script:IdA))
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdA -State $(if ($Project -ceq 'agentspace') { $State } else { 'running' })) (Merge-Scenario (Get-HealthyAnswers -Id $script:IdBox -State $(if ($Project -ceq 'swimcoach') { $State } else { 'running' })) (Merge-Scenario (Get-PatchAnswers $script:IdA) (Get-PatchAnswers $script:IdBox))))
    $script:HostsBefore = Get-FileBytesOrNull $fx.HostsFile
  }
  function Get-Kinds { @(Get-AwsCalls | ForEach-Object { $_.a[0] + ' ' + $_.a[1] }) }
  # Problems of a run that started nothing: no `ec2 start-instances`, no Session Manager call, and the
  # registry as it was, the lock still held by the case.
  function Get-NotStartedProblems([string]$Project, [switch]$AnyReads) {
    $k = @(Get-Kinds)
    if ($k -ccontains 'ec2 start-instances') { 'ec2 start-instances was called with the lock held' }
    if ($k -ccontains 'ec2 wait') { 'ec2 wait was called with the lock held' }
    if (-not $AnyReads -and @($k | Where-Object { $_ -ceq 'ec2 describe-instances' }).Count -ne 1) { 'The state was not read with exactly one ec2 describe-instances' }
    if (@($k | Where-Object { $_ -clike 'ssm *' }).Count -gt 0) { 'A Session Manager call was made after the refusal' }
    if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $script:HostsBefore)) { 'hosts.json was changed' }
    if (Test-LockFree (Get-ProvisionLockPath $Project)) { 'The case''s hold of the lock was lost' }
  }
  # Problems of a run that took the lock for no longer than a moment: no call found it held (it was free at
  # each call), and it is free now.
  function Get-HoldsNothingProblems([string]$Project) {
    $c = @(Get-AwsCalls | Where-Object { @($_.plHeld) -ccontains $Project })
    if ($c.Count -gt 0) { "The lock was held while $($c.Count) aws call(s) ran, so up held it past its try" }
    if (-not (Test-LockFree (Get-ProvisionLockPath $Project))) { 'The lock is still held after the run' }
  }
  $nested = @{ AGENTSPACE_NESTED = '1' }
  $diag = @{ AGENTSPACE_NESTED = '1'; AGENTSPACE_DIAGNOSTIC = '1' }

  # ================== agentspace-operator up ==================
  $u = "${sec}: agentspace-operator up"
  foreach ($case in @(
      @('up -Host <project>', @('up', '-Host', 'agentspace'), $nested),
      @('up -Host <project> -Alias <alias>', @('up', '-Host', 'agentspace', '-Alias', 'lease-1.test'), $nested),
      @('up -Host <project> -Quiet', @('up', '-Host', 'agentspace', '-Quiet'), $nested),
      @('up -Host <project> not nested, which would push the token', @('up', '-Host', 'agentspace'), @{ AGENTSPACE_TIMEZONE = $zone })
    )) {
    Test-HostCase "${u}: a stopped host whose provision.lock is held is not started, and the refusal is exact: $($case[0])" ([string[]]$case[1]) @{
      Exit = 1; Stderr = ((Get-HeldMessage 'agentspace') + "`n")
      Check = { param($run, $started) Get-NotStartedProblems 'agentspace' } } -Setup {
      Set-Hosts 'agentspace' 'stopped'
      Hold-ProvisionLock 'agentspace'
    } -Environment ([hashtable]$case[2])
  }
  Test-HostCase "${u}: up -Host swimcoach, a host like any other (D128), refuses a stopped host whose lock is held and names 'swimcoach'" @('up', '-Host', 'swimcoach') @{
    Exit = 1; Stderr = ((Get-HeldMessage 'swimcoach') + "`n")
    Check = { param($run, $started) Get-NotStartedProblems 'swimcoach' } } -Setup {
    Set-Hosts 'swimcoach' 'stopped'
    Hold-ProvisionLock 'swimcoach'
  } -Environment $nested
  Test-HostCase "${u}: a stopping host whose lock is held is refused the same way: no ec2 start-instances, no ec2 wait" @('up', '-Host', 'agentspace') @{
    Exit = 1; Stderr = ((Get-HeldMessage 'agentspace') + "`n")
    Check = { param($run, $started) Get-NotStartedProblems 'agentspace' } } -Setup {
    Set-Hosts 'agentspace' 'stopping'
    Hold-ProvisionLock 'agentspace'
  } -Environment $nested

  Test-HostCase "${u}: a lock that cannot be tried, a folder at its path, fails with Cannot take <path>: <error>. and starts nothing" @('up', '-Host', 'agentspace') @{
    Exit = 1
    Check = { param($run, $started)
      $l = @($run.Stderr -split "`
" | Where-Object { $_ -ne '' })
      if ($l.Count -ne 1 -or $l[0] -cnotmatch '^agentspace: Cannot take .+: .+\.$') { 'Stderr is not the one line agentspace: Cannot take <path>: <error>.' }
      $k = @(Get-Kinds)
      if ($k -ccontains 'ec2 start-instances') { 'ec2 start-instances was called' } } } -Setup {
    Set-Hosts 'agentspace' 'stopped'
    New-HomeFolder (Get-ProvisionLockPath 'agentspace')
  } -Environment $nested
  Test-HostCase "${u}: a stopped host whose lock file is missing is started as today (the calls, the Starting and Ready lines), up holds nothing and makes neither the lock file nor the host's folder" @('up', '-Host', 'agentspace') @{
    Exit = 0; Stderr = (Join-Lines @("Starting $idA...", "Ready: $idA")); Calls = (Get-StartCalls $idA)
    Check = { param($run, $started)
      Get-HoldsNothingProblems 'agentspace'
      if (Test-Path -LiteralPath (Get-ProvisionLockPath 'agentspace')) { 'up made the lock file' }
      if (Test-Path -LiteralPath (Split-Path -Parent (Get-ProvisionLockPath 'agentspace'))) { 'up made the host''s folder' } } } -Setup { Set-Hosts 'agentspace' 'stopped' } -Environment $nested
  Test-HostCase "${u}: a stopped host whose lock file is there and free is started as today, and up holds nothing" @('up', '-Host', 'agentspace') @{
    Exit = 0; Stderr = (Join-Lines @("Starting $idA...", "Ready: $idA")); Calls = (Get-StartCalls $idA)
    Check = { param($run, $started) Get-HoldsNothingProblems 'agentspace' } } -Setup {
    Set-Hosts 'agentspace' 'stopped'
    Hold-ProvisionLock 'agentspace'
    Close-ProvisionLock
  } -Environment $nested
  Test-HostCase "${u}: a stopped host whose lock another project holds is started as today" @('up', '-Host', 'agentspace') @{
    Exit = 0; Stderr = (Join-Lines @("Starting $idA...", "Ready: $idA")); Calls = (Get-StartCalls $idA)
    Check = { param($run, $started) Get-HoldsNothingProblems 'agentspace' } } -Setup {
    Set-Hosts 'agentspace' 'stopped'
    Hold-ProvisionLock 'swimcoach'
  } -Environment $nested
  Test-HostCase "${u}: a running host whose lock is held is unchanged: no start, success, Ready, the calls of a running host" @('up', '-Host', 'agentspace') @{
    Exit = 0; Stderr = "Ready: $idA`n"; Calls = 'any'
    Check = { param($run, $started)
      Get-NotStartedProblems 'agentspace' -AnyReads
      # The calls of a running host are two reads of its state, as today; the held lock's own state read (step 1a) MAY make it three, and nothing else is called.
      $c = @(Get-AwsCalls)
      if ($c.Count -lt 2 -or $c.Count -gt 3 -or @($c | Where-Object { $_.Text -cne (Get-CallDescribe $idA) }).Count -gt 0) { 'The AWS calls are not two or three reads of the instance''s state' } } } -Setup {
    Set-Hosts 'agentspace' 'running'
    Hold-ProvisionLock 'agentspace'
  } -Environment $nested

  # ================== The ProxyCommand's own up ==================
  $pn = 'operator.md#the-proxycommand'
  $proxyProgram = Get-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD'
  $proxyArg = @('agentspace-host.agentspace')
  function Test-ProxyCase([string]$Name, [string[]]$Arguments, [hashtable]$Environment, [scriptblock]$Setup, [int]$Exit, [scriptblock]$Check) {
    try {
      if (-not $proxyProgram) { Write-ConformanceResult -Name $Name -Status FAIL -Reason 'Neither AGENTSPACE_SSH_PROXY_CMD nor its default names a program'; return }
      Reset-HostCase
      & $Setup
      $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD' -ConformanceHome $fx.H -Arguments $Arguments -Environment ($fx.Env + $Environment) -TimeoutSeconds 120
      $p = [System.Collections.Generic.List[string]]::new()
      if ($r.TimedOut) { $p.Add('It timed out') } elseif ($r.ExitCode -ne $Exit) { $p.Add("Exit $($r.ExitCode), not $Exit") }
      if ($r.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
      if ($r.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
      if (@(Get-SshCalls).Count -gt 0 -or @(Get-ScpCalls).Count -gt 0) { $p.Add('ssh or scp was started') }
      foreach ($m in @(& $Check $r)) { if ($m) { $p.Add([string]$m) } }
      if ($p.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
      else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($p -join '; ')) }
    } catch {
      $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
      Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
    }
  }
  function Get-TunnelCount { @(Get-Kinds | Where-Object { $_ -ceq 'ssm start-session' }).Count }
  function Get-ErrLines($Run) { @($Run.Stderr -split "`r?`n" | Where-Object { $_ -ne '' }) }

  foreach ($pc in @(@('without AGENTSPACE_DIAGNOSTIC', $nested), @('with AGENTSPACE_DIAGNOSTIC=1', $diag))) {
    Test-ProxyCase "${pn}: a stopped host whose provision.lock is held is not started, $($pc[0]): exit 1, stderr is exactly the held-lock message, one state read, no start, no tunnel" $proxyArg $pc[1] { Set-Hosts 'agentspace' 'stopped'; Hold-ProvisionLock 'agentspace' } 1 {
      param($r)
      Get-NotStartedProblems 'agentspace'
      if ((Get-TunnelCount) -gt 0) { 'A tunnel was started' }
      if ($r.Stderr -cne ((Get-HeldMessage 'agentspace') + "`n")) { 'Stderr is not exactly the held-lock message' }
    }
  }
  Test-ProxyCase "${pn}: a stopping host whose provision.lock is held is refused the same way: exit 1, exact message, no start, no wait, no tunnel" $proxyArg $nested { Set-Hosts 'agentspace' 'stopping'; Hold-ProvisionLock 'agentspace' } 1 {
    param($r)
    Get-NotStartedProblems 'agentspace'
    if ((Get-TunnelCount) -gt 0) { 'A tunnel was started' }
    if ($r.Stderr -cne ((Get-HeldMessage 'agentspace') + "`n")) { 'Stderr is not exactly the held-lock message' }
  }
  Test-ProxyCase "${pn}: a lock that cannot be tried, a folder at its path, fails as up fails in caller mode: exit 1, the Could not reach the host line, no start, no tunnel" $proxyArg $nested { Set-Hosts 'agentspace' 'stopped'; New-HomeFolder (Get-ProvisionLockPath 'agentspace') } 1 {
    param($r)
    if (@(Get-Kinds) -ccontains 'ec2 start-instances') { 'ec2 start-instances was called' }
    if ((Get-TunnelCount) -gt 0) { 'A tunnel was started' }
    $l = @(Get-ErrLines $r)
    if ($l.Count -eq 0 -or $l[-1] -cne $couldNotReach) { 'The last line of stderr is not the Could not reach the host line' }
  }
  Test-ProxyCase "${pn}: a stopped host whose lock is free is started: the start, the patch check, one tunnel, exit 0, and the proxy holds nothing" $proxyArg $nested { Set-Hosts 'agentspace' 'stopped' } 0 {
    param($r)
    $k = @(Get-Kinds)
    if ($k -cnotcontains 'ec2 start-instances') { 'ec2 start-instances was not called with the lock free' }
    if ((Get-TunnelCount) -ne 1) { 'The tunnel was not started exactly once' }
    Get-HoldsNothingProblems 'agentspace'
  }
  Test-ProxyCase "${pn}: a stopped host whose lock another project holds is started: the start and one tunnel, exit 0" $proxyArg $nested { Set-Hosts 'agentspace' 'stopped'; Hold-ProvisionLock 'swimcoach' } 0 {
    param($r)
    if (@(Get-Kinds) -cnotcontains 'ec2 start-instances') { 'ec2 start-instances was not called' }
    if ((Get-TunnelCount) -ne 1) { 'The tunnel was not started exactly once' }
  }
  Test-ProxyCase "${pn}: a running host whose lock is held is unchanged: no start, one tunnel, exit 0" $proxyArg $nested { Set-Hosts 'agentspace' 'running'; Hold-ProvisionLock 'agentspace' } 0 {
    param($r)
    if (@(Get-Kinds) -ccontains 'ec2 start-instances') { 'ec2 start-instances was called for a running host' }
    if ((Get-TunnelCount) -ne 1) { 'The tunnel was not started exactly once' }
  }
}
Exit-ConformanceRun
