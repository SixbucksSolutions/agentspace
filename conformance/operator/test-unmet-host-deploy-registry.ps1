#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `deploy`'s steps 4 to 6 for a host, swimcoach's included (docs/operator.md, "deploy",
# "The host registry, as the operator uses it", "Laptop files", "The test seam"; docs/state.md, "The
# host registry", "The instance ID", "The host registry lock"; D45, D49, D55). Card #0156
# (E0.07-T04-S02): the registry's removal and write of the instance ID, `Instance: <id>`, a registry
# that cannot be written, hosts.lock held, the failures of `cloudformation deploy`, and `sync` run with
# deploy's -Host and -Quiet.
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that
# log every call, and what existed when the call arrived (the host registry's text among it), and answer
# from files beside them (conformance/operator/host-commands-common.ps1). A case that runs `sync` lets
# its ssh and scp stand-ins succeed, and PATH holds no go. Each case checks the AWS CLI calls in order,
# the messages on stderr, the exit code, and the registry's bytes.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. Every ID is made up, and a failure reason never
# quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-deploy-registry.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$deployFailed = 'agentspace: Stack deploy failed; see the stack events in the console.'
$templatePattern = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace\.yaml$'
function Get-DeployCall([string]$Stack, [string[]]$Overrides = @()) {
  $a = @('cloudformation', 'deploy', '--region', 'us-east-2', '--stack-name', $Stack, '--template-file', $templatePattern,
    '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$Stack")
  if ($Overrides.Count -gt 0) { $a += '--parameter-overrides'; $a += $Overrides }
  , $a
}

Invoke-HostFile -FileName 'test-unmet-host-deploy-registry.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox; $idA = $script:IdA; $idNew = $script:IdNew
  $stack = 'agentspace-host-agentspace'
  $ca = ([IO.File]::ReadAllText((Join-Path $fx.CaDir 'agentspace_ca.pub')).Trim() -split '\s+')[0..1] -join ' '
  # A linux/arm64 host's creation parameters: ImageId=<image> right after CaPublicKey (dev lead, 2026-11-28, for v1.0-T00, pin L2).
  $createOverrides = @("SshPublicKey=$($fx.PubKey)", "SubnetId=$($fx.SubnetValue)", "VpcId=$($fx.VpcValue)", "HostName=$stack", "CaPublicKey=$ca", "ImageId=$($script:StandInImage)")
  $armParameter = $script:ArmImageParameter
  $attempt = '2026-01-01T00:00:00Z'
  $recNone = @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'creating' -LastAttempt $attempt))
  $recOld = @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'creating' -InstanceId $idA -LastAttempt $attempt))
  # The machine differs from the stack's m9g.xlarge. The registry records EC2's answer (D261 G11).
  $machineType = 'c9g.xlarge'
  $recNew = @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'creating' -InstanceId $idNew -LastAttempt $attempt -Typed -InstanceType $machineType))
  $doesNotExist = New-Step '' "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $stack does not exist" 254
  $stackDone = New-Step (New-StackDoc -StackName $stack -Id $idNew -Status 'CREATE_COMPLETE')
  $deploying = "Deploying stack '$stack' in us-east-2..."
  $registryIs = { param($Want, [string]$What) if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes $Want))) { "hosts.json is not $What" } }
  # The calls a `deploy -Host` of a new stack that succeeds makes: the existence check, the read of the linux/arm64
  # image's public parameter (pin L2), the deploy, the stack and machine reads, the call that names the host in the EC2
  # console (here with no number, as there is no project list), then sync's start-and-wait of a running host launched long ago.
  # `sync` makes no Session Manager call after it: its connection waits for the patch run on the host (#0652).
  $fullCalls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides), (Get-CallStack $stack), (Get-CallDescribe $idNew), (Get-CallTags $idNew), (Get-CallDescribe $idNew), (Get-CallDescribe $idNew))
  function Set-FullFlow([string[]]$Records, $StackSteps) {
    Set-HostsRecords $Records
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdNew -Type $machineType) @{ "cloudformation describe-stacks $stack" = @($StackSteps) })
  }

  # ============ Step 5: the instance ID removed from the record, read from the stack, written again ============
  $d = 'operator.md#deploy'
  Test-HostCase "${d}: deploy -Host <project> of a new stack that succeeds prints Instance: <id>, writes the ID into the host's record, leaves its state alone, and runs sync, exit 0" @('deploy', '-Host', 'agentspace') @{
    Exit = 0; StderrLines = @((Get-NoSharedLine), $deploying, "Instance: $idNew", 'Syncing the host...'); Calls = $fullCalls; SshCalls = 'any'; ScpCalls = 'any'
    Check = { param($run, $started) & $registryIs $recNew 'the two records, the host''s holding the stack''s InstanceId output with its state and last attempt as they were' } } -Setup {
    Set-FullFlow $recNone @($doesNotExist, $stackDone)
  }
  Test-HostCase "${d}: step 5 removes the old instance ID from the record before it reads the stack, so the ID comes from the stack as the deploy left it, never from the record" @('deploy', '-Host', 'agentspace') @{
    Exit = 0
    Calls = @((Get-CallStack $stack), (Get-DeployCall $stack), (Get-CallStack $stack), (Get-CallDescribe $idNew), (Get-CallTags $idNew), (Get-CallDescribe $idNew), (Get-CallDescribe $idNew)); SshCalls = 'any'; ScpCalls = 'any'
    Check = { param($run, $started)
      $c = @(Get-AwsCalls)
      if ($c.Count -ge 3) {
        if ((Get-RecordMember ([string]$c[0].hosts) 'agentspace' 'instance_id') -cne $script:IdA -or (Get-RecordMember ([string]$c[1].hosts) 'agentspace' 'instance_id') -cne $script:IdA) { 'The old instance ID was removed before cloudformation deploy had run' }
        if ($null -ne (Get-RecordMember ([string]$c[2].hosts) 'agentspace' 'instance_id')) { 'The record still held an instance ID when the stack''s output was read' }
      }
      if ($c.Count -ge 5) {
        if ($null -ne (Get-RecordMember ([string]$c[3].hosts) 'agentspace' 'instance_id')) { 'An instance ID was recorded before the machine answered' }
        if ((Get-RecordMember ([string]$c[4].hosts) 'agentspace' 'instance_id') -cne $script:IdNew) { 'The new instance ID was missing when the host was named' }
        if ($null -ne (Get-RecordMember ([string]$c[3].hosts) 'agentspace' 'instance_type')) { 'A type was recorded before the machine answered' }
        if ((Get-RecordMember ([string]$c[4].hosts) 'agentspace' 'instance_type') -cne $machineType) { 'The machine type was missing when the host was named' }
      }
      & $registryIs $recNew 'the two records, the host''s now holding the new instance ID and the machine''s type' } } -Setup {
    Set-FullFlow $recOld @((New-Step (New-StackDoc -StackName $stack -Id $idNew -Status 'UPDATE_COMPLETE')))
  }
  Test-HostCase "${d}: a stack with no InstanceId output fails step 5 with no instance ID in the record, which the next command reads from the stack, and runs no sync" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StderrLines = @($deploying, "agentspace: Stack '$stack' has no InstanceId output."); Calls = @((Get-CallStack $stack), (Get-DeployCall $stack), (Get-CallStack $stack))
    Check = { param($run, $started) & $registryIs $recNone 'the two records, the host''s with the old instance ID removed and no other change' } } -Setup {
    Set-HostsRecords $recOld
    Set-AwsScenario @{ "cloudformation describe-stacks $stack" = @((New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE'))) }
  }
  # swimcoach's host is a host like any other (D128): its stack that exists is updated with no parameter, and step 5
  # removes its old instance ID before the stack is read, then writes the stack's.
  $swStack = 'agentspace-host-swimcoach'
  Test-HostCase "${d}: deploy -Host swimcoach writes the new instance ID into swimcoach's record and prints Instance: <id> and runs sync even when EC2 first reports no machine, with no image read" @('deploy', '-Host', 'swimcoach') @{
    Exit = 0; StderrLines = @("Deploying stack '$swStack' in us-east-2...", "Instance: $idNew"); SshCalls = 'any'; ScpCalls = 'any'
    Calls = @((Get-CallStack $swStack), (Get-DeployCall $swStack), (Get-CallStack $swStack), (Get-CallDescribe $idNew), (Get-CallTags $idNew -Project 'swimcoach'), (Get-CallDescribe $idNew), (Get-CallDescribe $idNew))
    Check = { param($run, $started)
      $c = @(Get-AwsCalls)
      if ($c.Count -ge 3) {
        if ((Get-RecordMember ([string]$c[1].hosts) 'swimcoach' 'instance_id') -cne $script:IdBox) { 'swimcoach''s old instance ID was removed before cloudformation deploy had run' }
        if ($null -ne (Get-RecordMember ([string]$c[2].hosts) 'swimcoach' 'instance_id')) { 'swimcoach''s record still held an instance ID when the stack''s output was read' }
      }
      & $registryIs @((New-BoxRecord $script:IdNew -NoInstanceType)) 'swimcoach''s record holding the new ID alone after sync' } } -Setup {
    Set-HostsRecords @((New-BoxRecord))
    # EC2 sees the new machine only at sync. The first read gives deploy no type to record.
    $answers = Get-HealthyAnswers -Id $script:IdNew
    $key = "ec2 describe-instances $script:IdNew"
    $answers[$key] = @((New-Step '{"Reservations":[]}')) + $answers[$key]
    Set-AwsScenario (Merge-Scenario $answers @{ "cloudformation describe-stacks $swStack" = @((New-Step (New-StackDoc -StackName $swStack -Id $script:IdNew))) })
  }
  Test-HostCase "${d}: with no host registry at all, a deploy of swimcoach is refused with the no-host message: no AWS call, and no hosts.json is written (plant R3-missing-file-is-empty)" @('deploy', '-Host', 'swimcoach') @{
    Exit = 1; Stderr = "agentspace: Project 'swimcoach' has no host; provision -Host swimcoach makes one.`n"; Calls = @(); SshCalls = @(); ScpCalls = @()
    Check = { param($run, $started) if (Test-Path -LiteralPath $fx.HostsFile) { 'A hosts.json was written by a refused deploy' } } } -Setup {
    Remove-HomePath $fx.HostsFile
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdNew) @{ "cloudformation describe-stacks $swStack" = @((New-Step (New-StackDoc -StackName $swStack -Id $script:IdNew))) })
  }
  Test-HostCase "${d}: a registry that cannot be written fails the removal with Cannot write <path>: <why>., and nothing after it runs (a read-only hosts.json)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-DeployCall $stack))
    Check = { param($run, $started)
      $m = [regex]::Match($run.Stderr, '(?m)^agentspace: Cannot write (.+): the file could not be replaced: Windows error 5\.$')
      if (-not $m.Success) { 'Stderr has no line agentspace: Cannot write <path>: the file could not be replaced: Windows error 5.' }
      elseif ($m.Groups[1].Value -ine $fx.HostsFile -and $m.Groups[1].Value -ine (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.HostsFile)) { 'The path is not the registry''s' }
      if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes $recOld))) { 'hosts.json was changed' }
      (Get-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.HostsFile)).IsReadOnly = $false
    } } -Setup {
    Set-HostsRecords $recOld
    Set-AwsScenario @{ "cloudformation describe-stacks $stack" = @((New-Step (New-StackDoc -StackName $stack -Id $script:IdNew -Status 'UPDATE_COMPLETE'))) }
    (Get-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.HostsFile)).IsReadOnly = $true
  }
  Test-HostCase "${d}: hosts.lock held past its 30 seconds fails the removal with the lock's message after about 30 seconds, and writes nothing" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-DeployCall $stack))
    Check = { param($run, $started)
      if ($run.Stderr -cnotmatch '(?m)^agentspace: The host registry''s lock .+ is held by another program; try again\.$') { 'Stderr has no line agentspace: The host registry''s lock <path> is held by another program; try again.' }
      if ($run.Elapsed -lt 28 -or $run.Elapsed -gt 60) { "The command waited $([int]$run.Elapsed) seconds, not about 30" }
      if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes $recOld))) { 'hosts.json was changed' }
      Close-HostsLock } } -Setup {
    Set-HostsRecords $recOld
    Set-AwsScenario @{ "cloudformation describe-stacks $stack" = @((New-Step (New-StackDoc -StackName $stack -Id $script:IdNew -Status 'UPDATE_COMPLETE'))) }
    Hold-HostsLock
  } -Timeout 150

  # ============ A failed cloudformation deploy ============
  $f = 'operator.md#deploy'
  Test-HostCase "${f}: a non-zero exit of cloudformation deploy fails with Stack deploy failed, exit 1, passes the CLI's stderr through, and goes no further: no read of the stack's events (plant vl2-person-deploy)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StderrLines = @((Get-NoSharedLine), $deploying, 'An error occurred (ValidationError) when calling the CreateChangeSet operation: no', $deployFailed)
    Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides))
    Check = { param($run, $started) & $registryIs $recNone 'the two records as they were' } } -Setup {
    Set-HostsRecords $recNone
    Set-AwsScenario @{ "cloudformation describe-stacks $stack" = @($doesNotExist); 'cloudformation deploy' = @((New-Step '' ("An error occurred (ValidationError) when calling the CreateChangeSet operation: no`n") 255)) }
  }
  Test-HostCase "${f}: an expired sign-in in cloudformation deploy's error text prints exactly the sign-in message instead" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides))
    Check = { param($run, $started)
      $lines = @($run.Stderr -split "`n" | Where-Object { $_ -ne '' })
      if ($lines[-1] -cne $signIn) { 'The last line is not the sign-in message' }
      if ($lines -ccontains $deployFailed) { 'The deploy-failed message was printed as well' } } } -Setup {
    Set-HostsRecords $recNone
    Set-AwsScenario @{ "cloudformation describe-stacks $stack" = @($doesNotExist); 'cloudformation deploy' = @((New-Step '' ("Unable to locate credentials. You can configure credentials by running `"aws login`".`n") 255)) }
  }

  # ============ Step 6: sync, as if run with deploy's own -Host and -Quiet ============
  $s6 = 'operator.md#deploy'
  Test-HostCase "${s6}: deploy -Host <project> runs sync for that host: its ssh calls go through the host's own alias, agentspace-host.<project>, one of them is the set-up's, and no scp is started for a Linux host" @('deploy', '-Host', 'agentspace') @{
    Exit = 0; Calls = $fullCalls; SshCalls = 'any'; ScpCalls = 'any'
    Check = { param($run, $started)
      $ssh = @(Get-SshCalls)
      if (@($ssh | Where-Object { [string]@($_.a)[-1] -cmatch 'agentspace-setup' }).Count -ne 1) { return 'sync did not make exactly one set-up connection' }
      foreach ($c in $ssh) { if (@($c.a) -cnotcontains 'agentspace-host.agentspace') { 'An ssh call does not name the host''s alias' } }
      if (@(Get-ScpCalls).Count -ne 0) { 'A Linux host was sent a file by scp' }
      Get-SignProblems 'agentspace' } } -Setup { Set-FullFlow $recNone @($doesNotExist, $stackDone) }
  Test-HostCase "${s6}: deploy -Quiet quiets its sync step too: nothing is printed on stderr, and the host is deployed and synced" @('deploy', '-Host', 'agentspace', '-Quiet') @{
    Exit = 0; Stderr = ''; Calls = $fullCalls; SshCalls = 'any'; ScpCalls = 'any' } -Setup { Set-FullFlow $recNone @($doesNotExist, $stackDone) }
  $failedLines = @('begun 1', 'step install', 'failed install 3 it ended with exit code 1') | ForEach-Object { "agentspace-setup: $_`n" }
  $syncFailed = "agentspace: The sync of the host failed at its step 'install': it ended with exit code 1. Its output is in /run/agentspace-setup/output on the host."
  Test-HostCase "${s6}: deploy exits 1 when sync fails (the host's script says that its install failed), and the last message is sync's" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'
    Check = { param($run, $started)
      $lines = @($run.Stderr -split "`n" | Where-Object { $_ -ne '' })
      if ($lines[-1] -cne $syncFailed) { 'The last line is not the failure of sync at its install step' }
      & $registryIs $recNew 'the two records, the host''s holding the new instance ID' } } -Setup {
    Set-FullFlow $recNone @($doesNotExist, $stackDone)
    Set-ProgramAnswer ssh -Out ($failedLines -join '') -Code 1 -SetupOnly
  }
}
Exit-ConformanceRun
