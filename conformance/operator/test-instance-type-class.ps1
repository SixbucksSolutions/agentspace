#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of O2 (D138; card #0314; story #0348, E1.2-T01-S03): `deploy -InstanceType <type>`
# refuses a type whose family (the part before the dot) is not one of the latest-generation C, M or R
# families the lease's size map uses: c9g, m9g and r9g on linux/arm64 (c8a, m8a and r8a on amd64).
# T class is among the refused, and so is a previous generation such as m8g or c6g. The refusal is a usage
# error that names the rule, and it comes before any AWS call (docs/operator.md, "Command line",
# "-InstanceType"). The form check of v0.07 (`m9g.xlarge`'s shape) is kept and is another file's.
#
# What it does: each case runs the operator in a throwaway home with the stand-ins of
# conformance/operator/host-commands-common.ps1, which log every call to `aws`, `ssh` and `scp`.
#   1. A refused type with -Host <project>, -Host swimcoach (a host like any other, D128) and with no -Host:
#      exit 1, nothing on stdout, exactly one line on stderr that starts with `agentspace: ` and holds
#      `-InstanceType`, the type as given and the arm64 families c9g, m9g and r9g, which are the rule; the
#      fake aws recorded NO call, no ssh or scp started, hosts.json is byte for byte as it was, and no
#      hosts\ or operator\ folder was made. The types: t3.micro, m8g.large (the previous generation of m9g),
#      c6g.12xlarge, m7i.metal-24xl, m9gd.large (a family that only starts like a listed one) and a.b.
#   2. A usage error is reported before the lock: with the host's provision.lock held, t3.micro is still
#      the class refusal, and no call is made.
#   3. An accepted type reaches the AWS stand-in as it did before: m9g.large, c9g.large, r9g.xlarge and
#      m9g.2xlarge with -Host <project>, and m9g.large with -Host swimcoach, make the existence check, the
#      deploy with InstanceType=<type> last, and the read of the stack, and the refusal's text is nowhere
#      on stderr.
# The message's own wording is the build's: the check does not pin it beyond what 1 lists, so that a
# rewording that still names the rule is not a failure.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential; before any program that can reach AWS starts, the check confirms that
# `aws sts get-caller-identity` fails under that environment, and reports SKIPPED if it does not. The
# instance IDs are made up, and a failure reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-instance-type-class.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'

Invoke-HostFile -FileName 'test-instance-type-class.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox; $idA = $script:IdA
  $sec = 'operator.md#command-line: -InstanceType'
  $stack = 'agentspace-host-agentspace'
  $swStack = 'agentspace-host-swimcoach'
  $utf8 = [Text.UTF8Encoding]::new($false)
  $attempt = '2026-01-01T00:00:00Z'
  $records = @((New-HostRecord -Project 'swimcoach' -State 'ready' -InstanceId $idBox -LastAttempt $attempt), (New-HostRecord -Project 'agentspace' -State 'ready' -InstanceId $idA -LastAttempt $attempt))
  $script:Before = $null
  $baseSetup = {
    Set-HostsRecords $records
    Set-AwsScenario @{
      "cloudformation describe-stacks $stack" = @(New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE'))
      "cloudformation describe-stacks $swStack" = @(New-Step (New-StackDoc -StackName $swStack -Status 'UPDATE_COMPLETE'))
    }
    $script:Before = Get-FileBytesOrNull $fx.HostsFile
  }

  # The problems of a class refusal: one line, the rule named, nothing called, nothing written.
  function Get-RefusalProblems($Run, [string]$Type) {
    $lines = @($Run.Stderr -split "`n" | Where-Object { $_ -ne '' })
    if ($lines.Count -ne 1) { "Stderr has $($lines.Count) lines, not the one usage message" }
    elseif ($lines[0] -cnotlike 'agentspace: *') { 'The message does not start with agentspace: ' }
    else {
      foreach ($w in @('-InstanceType', "'$Type'", 'c9g', 'm9g', 'r9g')) { if (-not $lines[0].Contains($w)) { "The message does not hold '$w'" } }
    }
    if (@(Get-AwsCalls).Count -gt 0) { "The AWS CLI was called $(@(Get-AwsCalls).Count) times, though the refusal comes before any AWS call" }
    if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $script:Before)) { 'hosts.json was changed' }
    if (Test-Path -LiteralPath $fx.OperatorDir) { 'An operator\ folder was made' }
    if ((Test-Path -LiteralPath $fx.HostsDir) -and @(Get-ChildItem -LiteralPath $fx.HostsDir -Force).Count -gt 0) { 'A hosts\ folder with content was made' }
  }

  # ---- 1. Refused types ----
  foreach ($type in @('t3.micro', 'm8g.large', 'c6g.12xlarge', 'm7i.metal-24xl', 'm9gd.large', 'a.b')) {
    foreach ($case in @(
        @('with -Host <project>', @('deploy', '-Host', 'agentspace', '-InstanceType', $type)),
        @('with -InstanceType before -Host', @('deploy', '-InstanceType', $type, '-Host', 'agentspace'))
      )) {
      Test-HostCase "${sec}: deploy $($case[0]) refuses $type, a usage error naming the rule, before any AWS call" ([string[]]$case[1]) @{
        Exit = 1; Calls = @()
        Check = { param($run, $started) Get-RefusalProblems $run $type } } -Setup $baseSetup
    }
  }
  foreach ($type in @('t3.micro', 'm8g.large')) {
    Test-HostCase "${sec}: deploy -Host swimcoach refuses $type the same way" @('deploy', '-Host', 'swimcoach', '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started) Get-RefusalProblems $run $type } } -Setup $baseSetup
    Test-HostCase "${sec}: deploy with no -Host (the box) refuses $type the same way" @('deploy', '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started) Get-RefusalProblems $run $type } } -Setup $baseSetup
  }

  # ---- 2. Before the lock ----
  Test-HostCase "${sec}: the class refusal comes before the lock: with the host's provision.lock held, deploy -InstanceType t3.micro is still the usage error, with no AWS call" @('deploy', '-Host', 'agentspace', '-InstanceType', 't3.micro') @{
    Exit = 1; Calls = @()
    Check = { param($run, $started)
      if ($run.Stderr -match 'already running|under way') { 'The lock''s refusal came before the usage error' }
      if (@(Get-AwsCalls).Count -gt 0) { 'The AWS CLI was called' }
      if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $script:Before)) { 'hosts.json was changed' } } } -Setup {
    & $baseSetup
    Hold-ProvisionLock 'agentspace'
  }

  # ---- 3. Accepted types ----
  foreach ($type in @('m9g.large', 'c9g.large', 'r9g.xlarge', 'm9g.2xlarge')) {
    Test-HostCase "${sec}: deploy -Host <project> -InstanceType $type is accepted and reaches the AWS stand-in with InstanceType=$type last" @('deploy', '-Host', 'agentspace', '-InstanceType', $type) @{
      Exit = 1; Calls = 'any'
      Check = { param($run, $started)
        $c = @(Get-AwsCalls)
        if ($c.Count -ne 3 -or $c[0].Text -cne (Get-CallStack $stack) -or $c[1].a[1] -cne 'deploy' -or $c[2].Text -cne (Get-CallStack $stack)) { 'The AWS stand-in was not reached by the existence check, the deploy and the read of the stack' }
        elseif ($c[1].a[$c[1].a.Count - 1] -cne "InstanceType=$type") { 'The last argument of cloudformation deploy is not InstanceType=<the type>' }
        if ($run.Stderr -match 'latest-generation|InstanceType MUST') { 'Stderr holds a refusal of the type' } } } -Setup $baseSetup
  }
  Test-HostCase "${sec}: deploy -Host swimcoach -InstanceType m9g.large is accepted too" @('deploy', '-Host', 'swimcoach', '-InstanceType', 'm9g.large') @{
    Exit = 1; Calls = 'any'
    Check = { param($run, $started)
      $c = @(Get-AwsCalls)
      if ($c.Count -ne 3 -or $c[0].Text -cne (Get-CallStack $swStack) -or $c[1].a[1] -cne 'deploy') { 'The AWS stand-in was not reached by swimcoach''s stack' }
      elseif ($c[1].a[$c[1].a.Count - 1] -cne 'InstanceType=m9g.large') { 'The last argument of cloudformation deploy is not InstanceType=m9g.large' } } } -Setup $baseSetup
}
Exit-ConformanceRun
