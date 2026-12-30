#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `deploy` given -Host (docs/operator.md, "deploy",
# "The stack", "Calls by command", "The host registry, as the operator uses it", "Command line"; docs/state.md,
# "Files in the checkout", "The host registry"; D39, D44, D45, D49, D55). Card #0156 (E0.07-T04-S02),
# against the rows of operator.md's "Which checks show it" for `deploy -Host`, the existence check's
# StackStatus, stack-parameters.json, -InstanceType and the registry's removal and write. The operator's
# folder per command and its sweep are checked by test-unmet-host-deploy-folders.ps1.
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that
# log every call and answer from files beside them (conformance/operator/host-commands-common.ps1),
# a made-up public key, a stack parameters file the case writes, and the home's throwaway CA. Every
# `cloudformation deploy` argument is compared exactly, in order, and the template's path as the
# pattern `...\.agentspace\operator\<32 hex>\agentspace.yaml`. Most cases end `deploy` at step 5 with a
# stack that has no InstanceId output, so that `sync` never runs; the cases that run it use ssh and scp
# stand-ins that succeed, and PATH holds no go.
#
# Cases: the existence check and every StackStatus the spec names, for a host; the arguments for a new
# stack and for an existing one; the image's read, `ssm get-parameter` of the platform's public
# parameter, once, as a stack is created, and `ImageId=<image>` right after CaPublicKey for a
# linux/arm64 host, never for an update (pin L2), with the read's failures and the image ID in no
# printed line for swimcoach's host, a host like any other (D128); stack-parameters.json naming
# HostName, CaPublicKey or ImageId, lacking SubnetId or VpcId, or missing; -InstanceType for a new and
# an existing stack. The failures of `cloudformation deploy`, step 5 (the instance ID removed, read, written,
# `Instance: <id>`) and step 6 (`sync`) are test-unmet-host-deploy-registry.ps1's.
# The box's own deploy cases ended with D128 (E1.0-T05-S01).
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. The key is made up, and so is every ID. A
# failure reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-deploy.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$templatePattern = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace\.yaml$'

# The `cloudformation deploy` call of Calls by command, as a list of arguments: the stack's name, the
# template in the command's own folder, the capability, the empty-change-set flag, the tag, then the
# overrides when there are any.
function Get-DeployCall([string]$Stack, [string[]]$Overrides = @()) {
  $a = @('cloudformation', 'deploy', '--region', 'us-east-2', '--stack-name', $Stack, '--template-file', $templatePattern,
    '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$Stack")
  if ($Overrides.Count -gt 0) { $a += '--parameter-overrides'; $a += $Overrides }
  , $a
}
function Get-DoesNotExist([string]$Stack) { "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $Stack does not exist" }

Invoke-HostFile -FileName 'test-unmet-host-deploy.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox; $idA = $script:IdA; $idNew = $script:IdNew
  $stack = 'agentspace-host-agentspace'
  $ca = ([IO.File]::ReadAllText((Join-Path $fx.CaDir 'agentspace_ca.pub')).Trim() -split '\s+')[0..1] -join ' '
  $key = $fx.PubKey
  $sub = "SubnetId=$($fx.SubnetValue)"; $vpc = "VpcId=$($fx.VpcValue)"
  $image = $script:StandInImage
  $armParameter = $script:ArmImageParameter
  # A linux/arm64 host's creation parameters (pin L2): ImageId=<image> right after CaPublicKey, no InstanceType.
  $createOverrides = @("SshPublicKey=$key", $sub, $vpc, "HostName=$stack", "CaPublicKey=$ca", "ImageId=$image")
  $noOutput = New-Step (New-StackDoc -StackName $stack)
  $noInstanceId = "agentspace: Stack '$stack' has no InstanceId output."
  $deploying = "Deploying stack '$stack' in us-east-2..."
  $rec = @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'creating' -LastAttempt '2026-01-01T00:00:00Z'))
  $recBytes = Get-HostsBytes $rec
  $registryIsAsWritten = { param($run, $started) if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $recBytes)) { 'hosts.json was changed' } }
  # A host whose record exists and whose stack is answered by $Steps (existence check, then step 5).
  function Set-HostStack($Steps, [hashtable]$More = @{}) {
    Set-HostsFile $recBytes
    Set-AwsScenario (Merge-Scenario @{ "cloudformation describe-stacks $stack" = @($Steps) } $More)
  }
  $setupNew = { Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254), $noOutput) }
  function Test-PathText([string]$Text, [string]$Path) {
    $Text -ieq $Path -or $Text -ieq (Assert-ConformancePath -ConformanceHome $fx.H -Path $Path)
  }

  # ============ The existence check, and a stack that does not exist ============
  $x = 'operator.md#deploy'
  Test-HostCase "${x}: deploy -Host <project> asks first whether the stack exists, with describe-stacks of its own stack; one that does not exist is created with the creation parameters: SshPublicKey, SubnetId and VpcId alone of the file, HostName and CaPublicKey, in that order" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = (Join-Lines @((Get-NoSharedLine), $deploying, $noInstanceId))
    Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides), (Get-CallStack $stack))
    Check = { param($run, $started)
      $d = @(Get-AwsCalls | Where-Object { $_.Text -like 'cloudformation deploy*' })
      if ($d.Count -eq 1 -and $d[0].tpl -and -not $d[0].tpl.exists) { 'The template did not exist when cloudformation deploy was called' } } } -Setup {
    Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254), $noOutput) -More @{}
    Set-ParamsFile ('{"version":0,"parameters":{"VpcId":"' + $fx.VpcValue + '","InstanceType":"m9g.4xlarge","SubnetId":"' + $fx.SubnetValue + '","RootVolumeGiB":"40"}}')
  }
  Test-HostCase "${x}: the stack's new parameters take no InstanceId and no member of the file but SubnetId and VpcId, beyond the ImageId that deploy reads, and the file's InstanceType never sizes a new host" @('deploy', '-Host', 'agentspace') @{
    Exit = 1
    Check = { param($run, $started)
      $d = @(Get-AwsCalls | Where-Object { $_.Text -like 'cloudformation deploy*' })
      if ($d.Count -ne 1) { return 'cloudformation deploy was not called once' }
      $t = $d[0].Text
      foreach ($bad in 'InstanceType', 'RootVolumeGiB', 'InstanceId', 'm9g.4xlarge') { if ($t.Contains($bad)) { "A new host's stack was deployed with '$bad'" } }
      if (-not $t.EndsWith(" ImageId=$image")) { 'The new stack''s last parameter is not ImageId=<the image the stand-in answered>' }
    } } -Setup {
    Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254), $noOutput)
    Set-ParamsFile ('{"version":0,"parameters":{"VpcId":"' + $fx.VpcValue + '","InstanceType":"m9g.4xlarge","SubnetId":"' + $fx.SubnetValue + '","RootVolumeGiB":"40"}}')
  }
  Test-HostCase "${x}: a failure whose text holds 'does not exist' in capitals still takes the create path" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides), (Get-CallStack $stack)) } -Setup {
    Set-HostStack @((New-Step '' 'AN ERROR OCCURRED: STACK WITH ID X DOES NOT EXIST' 254), $noOutput)
  }
  Test-HostCase "${x}: the output of cloudformation deploy is passed through as it is written, and a stack in REVIEW_IN_PROGRESS takes the create path with the creation parameters" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stdout = "deploy-stdout-marker`n"; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides), (Get-CallStack $stack)) } -Setup {
    Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'REVIEW_IN_PROGRESS')), $noOutput) -More @{ 'cloudformation deploy' = @(New-Step "deploy-stdout-marker`n") }
  }

  # ============ A stack that exists ============
  # Updated with every parameter's previous value, so no --parameter-overrides at all, and the public
  # key, the file and the CA are not read: the case removes the three, and deploy still reaches step 5.
  foreach ($status in 'CREATE_COMPLETE', 'UPDATE_COMPLETE', 'UPDATE_ROLLBACK_COMPLETE', 'IMPORT_COMPLETE', 'IMPORT_ROLLBACK_COMPLETE') {
    $st = $status
    Test-HostCase "${x}: a stack in $st is updated with no --parameter-overrides at all, and deploy reads neither the public key, the file nor the CA" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = @((Get-CallStack $stack), (Get-DeployCall $stack), (Get-CallStack $stack)) } -Setup {
      Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status $st)))
      Remove-HomePath $fx.ParamsFile
      Remove-HomePath $fx.PubKeyFile
      Hide-Ca
    }
  }
  Test-HostCase "${x}: deploy -Host <project> -InstanceType <type> of an existing stack passes InstanceType=<type> alone, the one way a host changes size" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = @((Get-CallStack $stack), (Get-DeployCall $stack @('InstanceType=m9g.2xlarge')), (Get-CallStack $stack)) } -Setup {
    Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE')))
    Remove-HomePath $fx.ParamsFile
    Remove-HomePath $fx.PubKeyFile
    Hide-Ca
  }
  Test-HostCase "${x}: deploy -Host <project> -InstanceType <type> of a new stack passes the creation parameters, with InstanceType=<type> last" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack ($createOverrides + 'InstanceType=m9g.2xlarge')), (Get-CallStack $stack)) } -Setup $setupNew
  Test-HostCase "${x}: deploy -Host <project> -InstanceType <type> of a stack in REVIEW_IN_PROGRESS passes the creation parameters, with InstanceType=<type> last" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.metal-24xl') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack ($createOverrides + 'InstanceType=m9g.metal-24xl')), (Get-CallStack $stack)) } -Setup {
    Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'REVIEW_IN_PROGRESS')), $noOutput)
  }
  Test-HostCase "${x}: deploy -Quiet prints no Deploying line, and still prints a failure" @('deploy', '-Host', 'agentspace', '-Quiet') @{
    Exit = 1; Stderr = "$noInstanceId`n"; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-DeployCall $stack $createOverrides), (Get-CallStack $stack)) } -Setup $setupNew

  # ============ The status that stops deploy, before any cloudformation deploy ============
  $rb = "agentspace: Stack '$stack' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region us-east-2 --stack-name $stack', then run 'agentspace-operator provision -Host agentspace' again."
  Test-HostCase "${x}: a stack in ROLLBACK_COMPLETE fails with the delete message before any cloudformation deploy, and writes no state" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = "$rb`n"; Calls = @(Get-CallStack $stack); Check = $registryIsAsWritten } -Setup {
    Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'ROLLBACK_COMPLETE')))
  }
  foreach ($status in 'CREATE_IN_PROGRESS', 'UPDATE_IN_PROGRESS', 'DELETE_IN_PROGRESS', 'ROLLBACK_IN_PROGRESS', 'UPDATE_COMPLETE_CLEANUP_IN_PROGRESS', 'UPDATE_ROLLBACK_IN_PROGRESS', 'UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS', 'IMPORT_IN_PROGRESS') {
    $st = $status
    Test-HostCase "${x}: a stack in $st fails with the try-later message before any cloudformation deploy, and writes no state" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Stderr = "agentspace: Stack '$stack' is $st; try again once that operation has finished.`n"; Calls = @(Get-CallStack $stack); Check = $registryIsAsWritten } -Setup {
      Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status $st)))
    }
  }
  foreach ($status in 'UPDATE_ROLLBACK_FAILED', 'DELETE_FAILED', 'ROLLBACK_FAILED') {
    $st = $status
    # A run goes on with the rollback of a stack in this one status, so a person's `deploy` says how (D252 A7).
    $next = if ($st -ceq 'UPDATE_ROLLBACK_FAILED') { " A lease on the host, or 'agentspace-operator provision -Host agentspace', goes on with it." } else { '' }
    Test-HostCase "${x}: a stack in $st fails with the message that names no delete command, before any cloudformation deploy" @('deploy', '-Host', 'agentspace') @{
      Exit = 1
      Stderr = "agentspace: Stack '$stack' is $st, which no update can start from. Look at its events; it can still hold the host's instance and disk, so do not delete it unless nothing on the host is to be kept.$next`n"
      Calls = @(Get-CallStack $stack); Check = $registryIsAsWritten } -Setup {
      Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status $st)))
    }
  }
  foreach ($case in @(
      @('has no StackStatus', '{"Stacks":[{"StackName":"x","Outputs":[]}]}', 'no Stacks[0].StackStatus'),
      @('has a StackStatus that is not a string', '{"Stacks":[{"StackName":"x","StackStatus":5}]}', 'no Stacks[0].StackStatus'),
      @('has no Stacks[0]', '{"Stacks":[]}', 'no Stacks[0].StackStatus')
    )) {
    $doc = $case[1]; $why = $case[2]
    Test-HostCase "${x}: an answer that $($case[0]) fails with Unexpected answer from cloudformation describe-stacks: $why." @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Stderr = "agentspace: Unexpected answer from cloudformation describe-stacks: $why.`n"; Calls = @(Get-CallStack $stack); Check = $registryIsAsWritten } -Setup {
      Set-HostStack @((New-Step $doc))
    }
  }
  Test-HostCase "${x}: an answer that is not JSON fails with Unexpected answer from cloudformation describe-stacks: not JSON." @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = "agentspace: Unexpected answer from cloudformation describe-stacks: not JSON.`n"; Calls = @(Get-CallStack $stack) } -Setup {
    Set-HostStack @((New-Step 'this is not json'))
  }
  Test-HostCase "${x}: an existence check that fails for another reason fails deploy with the CLI's own text (AWS failures), and makes no other call" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = "agentspace: An error occurred (AccessDenied) when calling the DescribeStacks operation: User is not authorized`n"; Calls = @(Get-CallStack $stack) } -Setup {
    Set-HostStack @((New-Step '' 'An error occurred (AccessDenied) when calling the DescribeStacks operation: User is not authorized' 254))
  }
  Test-HostCase "${x}: an existence check that fails because the sign-in has expired prints exactly the sign-in message" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = "$signIn`n"; Calls = @(Get-CallStack $stack) } -Setup {
    Set-HostStack @((New-Step '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255))
  }

  # ============ stack-parameters.json ============
  $sp = 'operator.md#deploy'
  $paramsWith = { param([string]$Members) '{"version":0,"parameters":{' + $Members + '}}' }
  $badMember = {
    param($run, [string]$Member)
    $m = [regex]::Match($run.Stderr.TrimEnd("`n"), '^agentspace: (.+) is not a valid stack parameters file: (.+)\.$')
    if (-not $m.Success) { return 'Stderr is not agentspace: <path> is not a valid stack parameters file: <reason>.' }
    if (-not (Test-PathText $m.Groups[1].Value $fx.ParamsFile)) { 'The path is not the stack parameters file''s' }
    if (-not $m.Groups[2].Value.Contains($Member)) { "The reason does not name $Member" }
    if ($m.Groups[2].Value.Contains("`n")) { 'The reason holds a line break' }
  }
  foreach ($member in 'HostName', 'CaPublicKey') {
    $mem = $member
    $members = '"SubnetId":"' + $fx.SubnetValue + '","VpcId":"' + $fx.VpcValue + '","' + $mem + '":"x"'
    Test-HostCase "${sp}: a stack parameters file that names $mem is refused for a new host's stack, before any call that changes anything" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Calls = @(Get-CallStack $stack); Check = { param($run, $started) & $badMember $run $mem; & $registryIsAsWritten $run $started } } -Setup {
      Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254))
      Set-ParamsFile (& $paramsWith $members)
    }
    Test-HostCase "${sp}: a stack parameters file that names $mem is not read for a host's stack that exists, so it is not refused" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = @((Get-CallStack $stack), (Get-DeployCall $stack), (Get-CallStack $stack)) } -Setup {
      Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE')))
      Set-ParamsFile (& $paramsWith $members)
    }
  }
  $needBoth = { param($run) $m = [regex]::Match($run.Stderr.TrimEnd("`n"), '^agentspace: (.+) MUST name SubnetId and VpcId for a new host''s stack\.$'); if (-not $m.Success) { 'Stderr is not agentspace: <path> MUST name SubnetId and VpcId for a new host''s stack.' } elseif (-not (Test-PathText $m.Groups[1].Value $fx.ParamsFile)) { 'The path is not the stack parameters file''s' } }
  foreach ($case in @(
      @('SubnetId', ('"VpcId":"' + $fx.VpcValue + '"')),
      @('VpcId', ('"SubnetId":"' + $fx.SubnetValue + '"')),
      @('both SubnetId and VpcId', '"InstanceType":"m9g.4xlarge"'),
      @('every member', '')
    )) {
    $members = $case[1]
    Test-HostCase "${sp}: a stack parameters file that lacks $($case[0]) is refused for a new host's stack with the message that names both, before any call that changes anything, writing nothing" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Calls = @(Get-CallStack $stack); Check = { param($run, $started) & $needBoth $run; & $registryIsAsWritten $run $started } } -Setup {
      Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254))
      Set-ParamsFile (& $paramsWith $members)
    }
    Test-HostCase "${sp}: a stack parameters file that lacks $($case[0]) is not refused for a host's stack that exists" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Calls = @((Get-CallStack $stack), (Get-DeployCall $stack), (Get-CallStack $stack)) } -Setup {
      Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE')))
      Set-ParamsFile (& $paramsWith $members)
    }
  }
  Test-HostCase "${sp}: a missing stack parameters file fails a new host's stack with Missing <path>; copy infra\stack-parameters.example.json and fill it in., before any call that changes anything" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = @(Get-CallStack $stack)
    Check = { param($run, $started)
      $m = [regex]::Match($run.Stderr.TrimEnd("`n"), '^agentspace: Missing (.+); copy infra\\stack-parameters\.example\.json and fill it in\.$')
      if (-not $m.Success) { 'Stderr is not agentspace: Missing <path>; copy infra\stack-parameters.example.json and fill it in.' }
      elseif (-not (Test-PathText $m.Groups[1].Value $fx.ParamsFile)) { 'The path is not the stack parameters file''s' } } } -Setup {
    Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254))
    Remove-HomePath $fx.ParamsFile
  }

  # ============ stack-parameters.json naming ImageId (dev lead, 2026-11-28, for v1.0-T00, pin L4) ============
  # deploy sets ImageId itself when it creates a stack, so a file that names it is not valid for a new stack, whatever
  # its value; a stack that exists does not read the file.
  $imageReason = 'it names the parameter ImageId, which deploy sets itself when it creates a stack'
  $withImage = '"SubnetId":"' + $fx.SubnetValue + '","VpcId":"' + $fx.VpcValue + '","ImageId":"' + $image + '"'
  $badImage = {
    param($run)
    $m = [regex]::Match($run.Stderr.TrimEnd("`n"), '^agentspace: (.+) is not a valid stack parameters file: (.+)\.$')
    if (-not $m.Success) { return 'Stderr is not agentspace: <path> is not a valid stack parameters file: <reason>.' }
    if (-not (Test-PathText $m.Groups[1].Value $fx.ParamsFile)) { 'The path is not the stack parameters file''s' }
    if ($m.Groups[2].Value -cne $imageReason) { "The reason is not exactly '$imageReason'" }
  }
  Test-HostCase "${sp}: a stack parameters file that names ImageId is refused for a new host's stack, with the exact reason, before any call that changes anything and with no ssm get-parameter" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = @(Get-CallStack $stack); Check = { param($run, $started) & $badImage $run; & $registryIsAsWritten $run $started } } -Setup {
    Set-HostStack @((New-Step '' (Get-DoesNotExist $stack) 254))
    Set-ParamsFile (& $paramsWith $withImage)
  }
  Test-HostCase "${sp}: a stack parameters file that names ImageId is not read for a host's stack that exists, so it is not refused and no parameter is passed" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = @((Get-CallStack $stack), (Get-DeployCall $stack), (Get-CallStack $stack)) } -Setup {
    Set-HostStack @((New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE')))
    Set-ParamsFile (& $paramsWith $withImage)
  }

  # ============ swimcoach's host, a host like any other (D128) ============
  # swimcoach's stack is agentspace-host-swimcoach, created with a host's creation parameters and the linux/arm64 image.
  $sw = 'operator.md#deploy'
  $swStack = 'agentspace-host-swimcoach'
  $swNoOutput = New-Step (New-StackDoc -StackName $swStack)
  function Set-SwStack($Steps, [hashtable]$More = @{}) {
    Set-HostsFile $recBytes
    Set-AwsScenario (Merge-Scenario @{ "cloudformation describe-stacks $swStack" = @($Steps) } $More)
  }
  $setupSwNew = { Set-SwStack @((New-Step '' (Get-DoesNotExist $swStack) 254), $swNoOutput) }
  Test-HostCase "${sw}: the image ID the stand-in answered is in no line deploy -Host swimcoach prints as it creates swimcoach's host's stack" @('deploy', '-Host', 'swimcoach') @{
    Exit = 1; Check = { param($run, $started) if ($run.Stdout.Contains($image) -or $run.Stderr.Contains($image)) { 'A line the operator printed holds the stand-in''s image ID' } } } -Setup $setupSwNew
  # The image's read fails: its message, exit 1, before cloudformation deploy and before step 4's removal.
  foreach ($case in @(
      @('a failed read prints the AWS CLI''s text', (New-Step '' 'An error occurred (AccessDenied) when calling the GetParameter operation: not allowed' 254), "agentspace: An error occurred (AccessDenied) when calling the GetParameter operation: not allowed`n"),
      @('an expired sign-in prints exactly the sign-in message', (New-Step '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255), "$signIn`n"),
      @('an answer with no Parameter.Value', (New-Step '{"Parameter":{}}'), "agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.`n"),
      @('a Parameter.Value that is not an image ID', (New-Step '{"Parameter":{"Value":"not-an-image"}}'), "agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.`n")
    )) {
    $step = $case[1]; $msg = $case[2]
    Test-HostCase "${sw}: deploy -Host swimcoach -InstanceType <type> for swimcoach's host with no stack, when $($case[0]), fails before cloudformation deploy with exit 1, and leaves the registry as it was" @('deploy', '-Host', 'swimcoach', '-InstanceType', 'm9g.2xlarge') @{
      Exit = 1; Stderr = $msg; Calls = @((Get-CallStack $swStack), (Get-CallGetParameter $armParameter)); Check = $registryIsAsWritten } -Setup {
      Set-SwStack @((New-Step '' (Get-DoesNotExist $swStack) 254), $swNoOutput) -More @{ 'ssm get-parameter' = @($step) }
    }
  }
}
Exit-ConformanceRun
