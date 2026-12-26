#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of O2 (D138; card #0314; story #0348, E1.2-T01-S03): `deploy -InstanceType <type>`
# refuses a type whose family (the part before the dot) is not one of the latest-generation C, M or R
# families of the command's platform in the lease's size map: c9g, m9g and r9g on linux/arm64, the
# default, and c8a, m8a and r8a on linux/amd64 and windows/amd64. `-Platform` decides, so m9g.large is
# refused on linux/amd64 and m8a.large on linux/arm64. T class is among the refused, and so is a previous
# generation such as m8g, m7i or c6g. The refusal is a usage error that names the rule and the platform,
# it comes before any AWS call, and it comes after the check that `-InstanceType` applies to deploy alone:
# a flag given to the wrong command is reported as that, whatever its value (docs/operator.md, "Command
# line", "-InstanceType"). The form check of v0.07 (`m9g.xlarge`'s shape) is kept and is another file's.
#
# From v1.15 (D206 G7; card #0545, E1.15-T01-S02) `windows/amd64` alone also takes the eight GPU types,
# g6.xlarge to g6.8xlarge and g6e.xlarge to g6e.8xlarge, exactly, and its refusal names them after its
# families. The Linux refusals are unchanged.
#
# What it does: each case runs the operator in a throwaway home with the stand-ins of
# conformance/operator/host-commands-common.ps1, which log every call to `aws`, `ssh` and `scp`.
#   1. A refused type with -Host <project>, -Host swimcoach (a host like any other, D128) and with no -Host:
#      exit 1, nothing on stdout, exactly one line on stderr that starts with `agentspace: ` and holds
#      `-InstanceType`, the type as given, `linux/arm64` and its families c9g, m9g and r9g, which are the
#      rule, and none of the amd64 families; the
#      fake aws recorded NO call, no ssh or scp started, hosts.json is byte for byte as it was, and no
#      hosts\ or operator\ folder was made. The types: t3.micro, m8g.large (the previous generation of m9g),
#      c6g.12xlarge, m7i.metal-24xl, m9gd.large (a family that only starts like a listed one) and a.b.
#   1a. The platform decides: with -Platform linux/amd64 or windows/amd64 a Graviton type (m9g.large,
#      c9g.large) and a T class one are refused, naming that platform and c8a, m8a and r8a and none of
#      c9g, m9g and r9g; m8a.large on linux/arm64, given or by default, is refused naming c9g, m9g and r9g;
#      each makes no AWS call and writes nothing.
#   1c. On windows/amd64 a GPU type that is not one of the eight, g6.12xlarge, g6.large, g6e.large and
#      g5.xlarge, is refused with that platform's message, byte for byte.
#   1d. On linux/amd64 and linux/arm64 two of the eight, g6.xlarge and g6e.4xlarge, are refused with those
#      platforms' messages, byte for byte as they were.
#   1b. Order: `up`, `status` and `grow` given -InstanceType with a refused value, m7i.metal-24xl and
#      t3.micro among them, report that it applies to deploy alone, never the family.
#   2. A usage error is reported before the lock: with the host's provision.lock held, t3.micro is still
#      the class refusal, and no call is made.
#   3. An accepted type reaches the AWS stand-in as it did before: m9g.large, c9g.large, r9g.xlarge and
#      m9g.2xlarge with -Host <project>, and m9g.large with -Host swimcoach, make the existence check, the
#      deploy with InstanceType=<type> last, and the read of the stack, and the refusal's text is nowhere
#      on stderr. On linux/amd64 and windows/amd64, m8a.large, c8a.large and r8a.xlarge are accepted too:
#      the registry holds no host there, so the next message is that the project has no host on that
#      platform, with no AWS call, and the refusal's text is nowhere on stderr. So are the eight GPU types
#      on windows/amd64.
# The message's own wording is the build's: the check does not pin it beyond what 1 lists, so that a
# rewording that still names the rule is not a failure. 1c and 1d are the exception: D206 G7 pins the
# windows/amd64 message byte for byte and leaves the Linux ones as they were. The results 1c, 1d and the
# GPU types of 3 add end in `(plants gp<k>-<name>, ...)`, naming the plants of
# conformance/operator/plants/patches that each MUST fail under.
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
  function Get-RefusalProblems($Run, [string]$Type, [string]$Platform = 'linux/arm64') {
    $mine = if ($Platform -ceq 'linux/arm64') { @('c9g', 'm9g', 'r9g') } else { @('c8a', 'm8a', 'r8a') }
    $other = if ($Platform -ceq 'linux/arm64') { @('c8a', 'm8a', 'r8a') } else { @('c9g', 'm9g', 'r9g') }
    $lines = @($Run.Stderr -split "`n" | Where-Object { $_ -ne '' })
    if ($lines.Count -ne 1) { "Stderr has $($lines.Count) lines, not the one usage message" }
    elseif ($lines[0] -cnotlike 'agentspace: *') { 'The message does not start with agentspace: ' }
    else {
      foreach ($w in (@('-InstanceType', "'$Type'", $Platform) + $mine)) { if (-not $lines[0].Contains($w)) { "The message does not hold '$w'" } }
      # The type as given is the message's own quotation, so the other architecture's families are looked for outside it.
      $rest = $lines[0].Replace("'$Type'", '')
      foreach ($w in $other) { if ($rest.Contains($w)) { "The message holds '$w', a family of the other architecture" } }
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
  # ---- 1a. The platform decides ----
  foreach ($case in @(
      @('linux/amd64', 'm9g.large'), @('linux/amd64', 'c9g.large'), @('linux/amd64', 't3.micro'),
      @('windows/amd64', 'm9g.large'), @('windows/amd64', 'r9g.xlarge'), @('windows/amd64', 'm7i.metal-24xl'),
      @('linux/arm64', 'm8a.large'), @('linux/arm64', 'c8a.large'))) {
    $platform = $case[0]; $type = $case[1]
    Test-HostCase "${sec}: deploy -Platform $platform -InstanceType $type is refused, naming $platform's families only, before any AWS call" @('deploy', '-Host', 'agentspace', '-Platform', $platform, '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started) Get-RefusalProblems $run $type $platform } } -Setup $baseSetup
  }
  Test-HostCase "${sec}: deploy -InstanceType m8a.large, with -Platform linux/arm64 left to its default, is refused as arm64's" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm8a.large') @{
    Exit = 1; Calls = @()
    Check = { param($run, $started) Get-RefusalProblems $run 'm8a.large' 'linux/arm64' } } -Setup $baseSetup
  Test-HostCase "${sec}: deploy -InstanceType m9g.large -Host agentspace -Platform linux/amd64 (-Platform last) is refused as amd64's" @('deploy', '-InstanceType', 'm9g.large', '-Host', 'agentspace', '-Platform', 'linux/amd64') @{
    Exit = 1; Calls = @()
    Check = { param($run, $started) Get-RefusalProblems $run 'm9g.large' 'linux/amd64' } } -Setup $baseSetup

  # ---- 1c, 1d. GPU types that are refused, with the message byte for byte (D206 G7) ----
  $families = @{ 'linux/arm64' = 'c9g, m9g or r9g'; 'linux/amd64' = 'c8a, m8a or r8a'; 'windows/amd64' = 'c8a, m8a or r8a' }
  $gpuText = ', or a GPU type from g6.xlarge to g6.8xlarge or g6e.xlarge to g6e.8xlarge'
  foreach ($case in @(
      @('windows/amd64', 'g6.12xlarge', '(plants gp29-gpu-types-not-named, gp30-any-g6-type-taken)'),
      @('windows/amd64', 'g6.large', '(plants gp29-gpu-types-not-named, gp30-any-g6-type-taken)'),
      @('windows/amd64', 'g6e.large', '(plants gp29-gpu-types-not-named, gp30-any-g6-type-taken)'),
      @('windows/amd64', 'g5.xlarge', '(plants gp29-gpu-types-not-named)'),
      @('linux/amd64', 'g6.xlarge', '(plants gp28-gpu-types-on-linux)'), @('linux/amd64', 'g6e.4xlarge', '(plants gp28-gpu-types-on-linux)'),
      @('linux/arm64', 'g6.xlarge', '(plants gp28-gpu-types-on-linux)'), @('linux/arm64', 'g6e.4xlarge', '(plants gp28-gpu-types-on-linux)'))) {
    $platform, $type, $plant = $case
    $want = "agentspace: -InstanceType MUST be of a latest-generation C, M or R family for $platform ($($families[$platform]); never T class)$(if ($platform -ceq 'windows/amd64') { $gpuText }), not '$type'."
    Test-HostCase "${sec}: deploy -Platform $platform -InstanceType $type is refused with that platform's message, byte for byte, before any AWS call $plant" @('deploy', '-Host', 'agentspace', '-Platform', $platform, '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started)
        Get-RefusalProblems $run $type $platform
        $lines = @($run.Stderr -split "`n" | Where-Object { $_ -ne '' })
        if ($lines.Count -eq 1 -and $lines[0].TrimEnd("`r") -cne $want) { 'The message is not the pinned one, byte for byte' } } } -Setup $baseSetup
  }

  # ---- 1b. Order: a flag given to the wrong command is reported as that ----
  foreach ($case in @(
      @('up', 'm7i.metal-24xl'), @('up', 't3.micro'), @('status', 't3.micro'), @('status', 'm8g.large'), @('grow', 'm7i.metal-24xl'), @('grow', 'm8a.large'))) {
    $cmd = $case[0]; $type = $case[1]
    Test-HostCase "${sec}: $cmd -Host agentspace -InstanceType $type is reported as applying to deploy alone, never as a family refusal" @($cmd, '-Host', 'agentspace', '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started)
        $lines = @($run.Stderr -split "`n" | Where-Object { $_ -ne '' })
        if ($lines.Count -ne 1 -or $lines[0] -cne 'agentspace: -InstanceType applies to deploy alone.') { 'The message is not "agentspace: -InstanceType applies to deploy alone."' }
        if (@(Get-AwsCalls).Count -gt 0) { 'The AWS CLI was called' } } } -Setup $baseSetup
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
  foreach ($case in @(@('linux/amd64', 'm8a.large'), @('linux/amd64', 'c8a.large'), @('windows/amd64', 'r8a.xlarge'), @('windows/amd64', 'm8a.large'))) {
    $platform = $case[0]; $type = $case[1]
    Test-HostCase "${sec}: deploy -Host <project> -Platform $platform -InstanceType $type is accepted: the next message is the missing host on that platform, with no AWS call" @('deploy', '-Host', 'agentspace', '-Platform', $platform, '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started)
        if ($run.Stderr -match 'latest-generation|InstanceType MUST') { 'Stderr holds a refusal of the type' }
        if ($run.Stderr -notmatch 'has no host') { 'Stderr does not hold the missing host''s message' }
        if (@(Get-AwsCalls).Count -gt 0) { 'The AWS CLI was called' } } } -Setup $baseSetup
  }
  foreach ($type in @('g6.xlarge', 'g6.2xlarge', 'g6.4xlarge', 'g6.8xlarge', 'g6e.xlarge', 'g6e.2xlarge', 'g6e.4xlarge', 'g6e.8xlarge')) {
    Test-HostCase "${sec}: deploy -Host <project> -Platform windows/amd64 -InstanceType $type, a GPU type, is accepted: the next message is the missing host, with no AWS call (plants gp27-gpu-types-refused)" @('deploy', '-Host', 'agentspace', '-Platform', 'windows/amd64', '-InstanceType', $type) @{
      Exit = 1; Calls = @()
      Check = { param($run, $started)
        if ($run.Stderr -match 'latest-generation|InstanceType MUST') { 'Stderr holds a refusal of the type' }
        if ($run.Stderr -notmatch 'has no host') { 'Stderr does not hold the missing host''s message' }
        if (@(Get-AwsCalls).Count -gt 0) { 'The AWS CLI was called' } } } -Setup $baseSetup
  }
  Test-HostCase "${sec}: deploy -Host swimcoach -InstanceType m9g.large is accepted too" @('deploy', '-Host', 'swimcoach', '-InstanceType', 'm9g.large') @{
    Exit = 1; Calls = 'any'
    Check = { param($run, $started)
      $c = @(Get-AwsCalls)
      if ($c.Count -ne 3 -or $c[0].Text -cne (Get-CallStack $swStack) -or $c[1].a[1] -cne 'deploy') { 'The AWS stand-in was not reached by swimcoach''s stack' }
      elseif ($c[1].a[$c[1].a.Count - 1] -cne 'InstanceType=m9g.large') { 'The last argument of cloudformation deploy is not InstanceType=m9g.large' } } } -Setup $baseSetup
}
Exit-ConformanceRun
