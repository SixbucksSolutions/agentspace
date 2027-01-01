#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the stacks role (E1.16-T01-S01, #0540; D215 S1 and S2; D216 P1 to P3), run through the test
# seam (docs/operator.md, "The stacks profile"): `cloudformation deploy` and `cloudformation delete-stack`, and no
# other call, run in a new session of the role `agentspace-stacks` when the AWS CLI's settings file holds that
# profile; what the operator does when the role cannot be taken, or when asking for it finds the sign-in lost; and that
# no value of a session is printed, logged, written or passed as an argument.
#
# A build before #0540 reports a FAIL for every result but those that show behavior it already has, which carry no
# plant. A build of the story MUST pass every result line.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) and the stand-ins of
# host-provision-common.ps1, whose `aws` logs every call with all its arguments, answers from a list for each
# `<service> <operation>`, and logs which of the scenario's `secrets` its environment holds, by name. In front of it
# each case puts a second script of this file's own, which logs for each call which secret each of the AWS CLI's
# credential variables holds, again by name. No log holds a value of an environment. A case makes the profile by
# writing a made-up AWS CLI settings file in its home: at the harness's AWS_CONFIG_FILE path, or at .aws\config with
# that variable unset. No real settings file is read or written, and no real AWS call is made. Every value of a
# session is made up.
#
# Every result also searches what its run left for the sessions' values: stdout, stderr, every argument of every
# call, and every file under the throwaway home but the stand-ins' own folder, which holds the scenario, and one more
# file: the home's owner lock, agentspace-conformance.lock in the home's root. The harness holds that file open with no
# sharing until the run ends (New-ConformanceHomeRoot), so nothing can read it, and writes nothing in it. It alone is
# passed over, by its full path, and any other file that cannot be read is a problem. One result shows that the search
# finds a value put where it looks.
#
# The plants each result names, `rs1` to `rs14`, are in docs/conformance.md, "E1.16-T01-S01's cases and plants".
#
# SAFETY. As host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`, `scp` and
# `go`, and every write under the throwaway home. A failure reason names what is wrong, and MUST NOT quote a
# program's output or a value. The account and the instance IDs are made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-stacks-role.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#the-stacks-profile'
$stack = 'agentspace-host-agentspace'
$networkStack = 'agentspace-network'
$hostId = $script:HpHostId
$oldTime = '2026-01-01T00:00:00Z'
$roleProfile = 'agentspace-stacks'
$roleArn = 'arn:aws:iam::123456789012:role/conformance/agentspace-stacks'
$roleLine = "agentspace: The role $roleProfile could not be taken: "
$deployFailed = 'agentspace: Stack deploy failed; see the stack events in the console.'
$signInWords = 'sign-in has expired'
$templatePattern = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace\.yaml$'
$networkTemplatePattern = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace-network\.yaml$'
$sharedTemplatePattern = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace-shared\.yaml$'
# The stack of `shared`, and the VPC, of a made-up ID, that its stack is in.
$sharedStack = 'agentspace-shared'
$sharedVpc = 'vpc-' + ('0a' * 8) + '2'
function Get-Selected([string]$Key) { $Key -like $Case }

# ---- The made-up values --------------------------------------------------------------------------------------------
# Three sessions, `sts assume-role`'s first, second and third answer. No value is a part of another.
$script:SrSessionValues = [ordered]@{}
foreach ($pair in @(@(1, 'one'), @(2, 'two'), @(3, 'three'))) {
  $script:SrSessionValues["id$($pair[0])"] = "made-up-access-key-id-$($pair[1])"
  $script:SrSessionValues["key$($pair[0])"] = "made-up+secret/access=key-$($pair[1])"
  $script:SrSessionValues["token$($pair[0])"] = "made-up+session/token-$($pair[1])=="
}
# What a case's own environment holds as inherited variables, and the profile it names.
$script:SrInherited = [ordered]@{
  'stale-security'   = 'made-up-stale-security-token'
  'stale-expiration' = 'made-up-stale-expiration'
  'stale-account'    = 'made-up-stale-account'
  'profile'          = 'conformance-other-profile'
}
function Get-SrSecrets {
  $all = @{}
  foreach ($k in $script:SrSessionValues.Keys) { $all[$k] = $script:SrSessionValues[$k] }
  foreach ($k in $script:SrInherited.Keys) { $all[$k] = $script:SrInherited[$k] }
  $all
}

# ---- The made-up settings files -------------------------------------------------------------------------------------
$profileText = "[default]`nregion = us-east-2`n`n[profile $roleProfile]`nrole_arn = $roleArn`nsource_profile = conformance-marker-source`n"
# A half-made profile: the header, with no role_arn under it.
$halfText = "[default]`nregion = us-east-2`n`n[profile $roleProfile]`nregion = us-east-2`n"
# Headers that are not the profile's: another profile, indented, commented out, a longer name, without the word
# `profile`, and with a blank after `[`.
$otherText = "[default]`nregion = us-east-2`n[profile someone-else]`nregion = us-east-2`n  [profile $roleProfile]`n# [profile $roleProfile]`n; [profile $roleProfile]`n[profile $roleProfile-2]`n[$roleProfile]`n[ profile $roleProfile]`nrole_arn = $roleArn`n"
# The Run Command profile alone.
$runCommandText = "[default]`nregion = us-east-2`n`n[profile agentspace-run-command]`nrole_arn = arn:aws:iam::123456789012:role/agentspace-run-command`nsource_profile = default`n"
function Set-SrSettings($H, [string]$Text, [string]$Relative = 'no-aws\config') {
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile $Relative) -Text $Text
}

# ---- The recorder of the credential variables -----------------------------------------------------------------------
# It runs before the stand-in `aws` of each call and reads the number that call will get. It logs, for each of the
# variables that is set, the name of the secret its value is, or `other`, and never a value.
$script:SrEnvScript = @'
$dir = $PSScriptRoot
$cfg = Get-Content -LiteralPath (Join-Path $dir 'scenario.json') -Raw | ConvertFrom-Json -AsHashtable
$n = 1
$seqFile = Join-Path $dir 'seq.txt'
if (Test-Path -LiteralPath $seqFile) { $n = [int](Get-Content -LiteralPath $seqFile -Raw).Trim() + 1 }
$held = @{}
foreach ($v in 'AWS_ACCESS_KEY_ID', 'AWS_SECRET_ACCESS_KEY', 'AWS_SESSION_TOKEN', 'AWS_SECURITY_TOKEN', 'AWS_CREDENTIAL_EXPIRATION', 'AWS_ACCOUNT_ID', 'AWS_PROFILE') {
  $value = [Environment]::GetEnvironmentVariable($v)
  if ($null -eq $value) { continue }
  $held[$v] = 'other'
  if ($cfg.ContainsKey('secrets') -and $cfg['secrets']) {
    foreach ($name in @($cfg['secrets'].Keys)) { if ($value -ceq [string]$cfg['secrets'][$name]) { $held[$v] = [string]$name; break } }
  }
}
[IO.File]::AppendAllText((Join-Path $dir 'sr-env-calls.log'), ((ConvertTo-Json -Compress -InputObject ([ordered]@{ n = $n; held = $held })) + "`n"))
'@
function Install-SrRecorder($H, $S) {
  Write-HpFile -H $H -Path (Join-Path $S.Dir 'sr-env.ps1') -Text $script:SrEnvScript
  [void](New-OperatorStandIn -ConformanceHome $H -Name 'aws' -Body @(
      ('"' + $script:HpPwsh + '" -NoProfile -File "%~dp0sr-env.ps1"'),
      ('"' + $script:HpPwsh + '" -NoProfile -File "%~dp0standin.ps1" aws %*'),
      'exit /b %ERRORLEVEL%'))
}
# The recorder's lines, the call's number to what its variables held.
function Get-SrHeld($S) {
  $held = @{}
  $log = Join-Path $S.Dir 'sr-env-calls.log'
  if (Test-Path -LiteralPath $log -PathType Leaf) {
    foreach ($line in @(Get-Content -LiteralPath $log | Where-Object { $_.Trim() -ne '' })) {
      $e = ConvertFrom-Json -InputObject $line -AsHashtable
      $held[[int]$e['n']] = $e['held']
    }
  }
  $held
}

# ---- The answers ----------------------------------------------------------------------------------------------------
# `sts assume-role`'s answer for session $N. $Change replaces a member of Credentials, and $Drop leaves one out.
function Get-SrAnswerText([int]$N, [hashtable]$Change = @{}, [string]$Drop = '') {
  $c = [ordered]@{
    AccessKeyId     = $script:SrSessionValues["id$N"]
    SecretAccessKey = $script:SrSessionValues["key$N"]
    SessionToken    = $script:SrSessionValues["token$N"]
    Expiration      = '2099-01-01T00:00:00+00:00'
  }
  foreach ($k in $Change.Keys) { $c[$k] = $Change[$k] }
  if ($Drop) { $c.Remove($Drop) }
  ConvertTo-Json -Compress -Depth 4 -InputObject ([ordered]@{
      Credentials     = $c
      AssumedRoleUser = [ordered]@{ AssumedRoleId = 'made-up-role-id:agentspace'; Arn = "arn:aws:sts::123456789012:assumed-role/$roleProfile/agentspace" }
    })
}
function New-SrAnswer([int]$N, [hashtable]$Change = @{}, [string]$Drop = '') { New-HpStep (Get-SrAnswerText $N $Change $Drop) }
# A network stack's outputs for the zones a and b of us-east-1, its IDs made up.
function New-SrNetworkOutputs {
  $outputs = @(
    @{ OutputKey = 'VpcId'; OutputValue = ('vpc-' + ('0a' * 8) + '1') }
    @{ OutputKey = 'Zone1'; OutputValue = 'us-east-1a' }
    @{ OutputKey = 'Subnet1'; OutputValue = ('subnet-' + ('0b' * 8) + '1') }
    @{ OutputKey = 'Zone2'; OutputValue = 'us-east-1b' }
    @{ OutputKey = 'Subnet2'; OutputValue = ('subnet-' + ('0c' * 8) + '1') }
  )
  New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject @{ Stacks = @(@{ StackName = $networkStack; StackStatus = 'CREATE_COMPLETE'; Outputs = $outputs }) })
}
# The AWS answers of one command's run, the role's among them.
function Get-SrAws([ValidateSet('new', 'resize', 'network', 'shared', 'retire')][string]$Command) {
  $aws = @{
    'configure get'   = @((New-HpStep "$roleArn`r`n"))
    'sts assume-role' = @((New-SrAnswer 1), (New-SrAnswer 2), (New-SrAnswer 3))
  }
  switch ($Command) {
    'new' {
      $aws['cloudformation describe-stacks'] = @((New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE'))
      $aws['cloudformation deploy'] = @((New-HpStep "deploy-out`n"))
    }
    'resize' {
      $aws['cloudformation describe-stacks'] = @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId), (New-HpStack $stack 'UPDATE_COMPLETE'))
      $aws['cloudformation deploy'] = @((New-HpStep "deploy-out`n"))
    }
    'network' {
      $aws['ec2 describe-availability-zones'] = @((New-HpStep '{"AvailabilityZones":[{"ZoneName":"us-east-1b"},{"ZoneName":"us-east-1a"}]}'))
      $aws['cloudformation describe-stacks'] = @((New-HpNoStack $networkStack), (New-SrNetworkOutputs))
      $aws['cloudformation deploy'] = @((New-HpStep "deploy-out`n"))
    }
    'shared' {
      $outputs = @(
        @{ OutputKey = 'LinuxInstanceProfile'; OutputValue = 'agentspace-shared-LinuxInstanceProfile-made0up1' }
        @{ OutputKey = 'WindowsInstanceProfile'; OutputValue = 'agentspace-shared-WindowsInstanceProfile-made0up2' }
        @{ OutputKey = 'SecurityGroup'; OutputValue = ('sg-' + ('0d' * 8) + '1') }
        @{ OutputKey = 'VpcId'; OutputValue = $sharedVpc }
      )
      $aws['cloudformation describe-stacks agentspace-shared'] = @((New-HpNoStack $sharedStack), (New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject @{ Stacks = @(@{ StackName = $sharedStack; StackStatus = 'CREATE_COMPLETE'; Outputs = $outputs }) })))
      $aws['cloudformation deploy'] = @((New-HpStep "deploy-out`n"))
    }
    'retire' {
      $aws['ec2 describe-snapshots'] = @((New-HpStep '{"Snapshots":[]}'))
      $aws['ec2 describe-volumes'] = @((New-HpStep '{"Volumes":[]}'))
      $aws['cloudformation describe-stacks'] = @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId), (New-HpNoStack $stack))
      $aws['cloudformation delete-stack'] = @((New-HpStep ''))
    }
  }
  $aws
}
function Set-SrScenario($H, $S, [hashtable]$Aws) {
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $Aws; rules = @(); secrets = (Get-SrSecrets) }
}

# ---- The commands and their homes -----------------------------------------------------------------------------------
# Each command: its arguments, the region its stack call is in, its exit code on the answers above, and its AWS calls
# with no profile, `<service> <operation>`, in order. A deploy here ends after its read-back, whose stack has no
# InstanceId output, so that no sync runs.
$script:SrCommands = @{
  new     = @{ Args = @('deploy', '-Host', 'agentspace'); Region = 'us-east-2'; Exit = 1; Stack = 'cloudformation deploy'
    Calls = @('cloudformation describe-stacks', 'ssm get-parameter', 'cloudformation describe-stacks', 'cloudformation deploy', 'cloudformation describe-stacks') }
  resize  = @{ Args = @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge'); Region = 'us-east-1'; Exit = 1; Stack = 'cloudformation deploy'
    Calls = @('cloudformation describe-stacks', 'cloudformation deploy', 'cloudformation describe-stacks') }
  network = @{ Args = @('network', '-Region', 'us-east-1'); Region = 'us-east-1'; Exit = 0; Stack = 'cloudformation deploy'
    Calls = @('ec2 describe-availability-zones', 'cloudformation describe-stacks', 'cloudformation deploy', 'cloudformation describe-stacks') }
  shared  = @{ Args = @('shared', '-Region', 'us-east-2'); Region = 'us-east-2'; Exit = 0; Stack = 'cloudformation deploy'
    Calls = @('cloudformation describe-stacks', 'cloudformation deploy', 'cloudformation describe-stacks') }
  retire  = @{ Args = @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace'); Region = 'us-west-2'; Exit = 0; Stack = 'cloudformation delete-stack'
    Calls = @('ec2 describe-volumes', 'ec2 describe-snapshots', 'cloudformation describe-stacks', 'cloudformation delete-stack', 'cloudformation describe-stacks', 'ec2 describe-volumes', 'ec2 describe-snapshots') }
}
# The arguments of Calls by command of each command's stack call.
function Get-SrStackArgs([string]$Command) {
  $region = $script:SrCommands[$Command].Region
  $head = @('cloudformation', 'deploy', '--region', $region, '--stack-name', $stack, '--template-file', $templatePattern,
    '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$stack", '--parameter-overrides')
  switch ($Command) {
    'new' {
      $head + @('re:^SshPublicKey=ssh-ed25519 ', 'SubnetId=SUBNET_VALUE', 'VpcId=VPC_VALUE', "HostName=$stack",
        're:^CaPublicKey=ssh-ed25519 [A-Za-z0-9+/=]+$', "ImageId=$($script:HpImage)")
    }
    'resize' { $head + @('InstanceType=m9g.2xlarge') }
    'network' {
      @('cloudformation', 'deploy', '--region', $region, '--stack-name', $networkStack, '--template-file', $networkTemplatePattern,
        '--no-fail-on-empty-changeset', '--tags', "project=$networkStack", '--parameter-overrides',
        'Zone1=us-east-1a', 'Zone2=us-east-1b', 'Zone3=', 'Zone4=', 'Zone5=', 'Zone6=')
    }
    'shared' {
      @('cloudformation', 'deploy', '--region', $region, '--stack-name', $sharedStack, '--template-file', $sharedTemplatePattern,
        '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$sharedStack", '--parameter-overrides', "VpcId=$sharedVpc")
    }
    'retire' { @('cloudformation', 'delete-stack', '--region', $region, '--output', 'json', '--stack-name', $stack) }
  }
}
# The record of a ready host `agentspace` in $Region, which a record names unless it is us-east-2.
function New-SrReadyRecord([string]$Region) {
  '{"project":"agentspace",' + $(if ($Region -cne 'us-east-2') { '"region":"' + $Region + '",' }) + '"stack":"' + $stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"m9g.xlarge","last_attempt_at":"' + $oldTime + '"}'
}
# The files of the host `agentspace` that a retire removes.
function Get-SrHostFiles($H) {
  $dir = Get-HpHostFolder $H 'agentspace'
  @((Join-Path $dir 'id_ed25519'), (Join-Path $dir 'id_ed25519.pub'), (Join-Path $dir 'provision.log'), (Get-HpAliasFile $H 'agentspace-host.agentspace'))
}
# The recorder, the home a command needs and its scenario.
function Initialize-SrRun {
  param($H, $S, [string]$Command, [hashtable]$Aws)
  Install-SrRecorder $H $S
  $region = $script:SrCommands[$Command].Region
  $records = switch ($Command) {
    'new' { @((New-HpRecord 'agentspace' 'creating' '' $oldTime)) }
    'network' { @() }
    'shared' { @() }
    default { @((New-SrReadyRecord $region)) }
  }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($records))
  if ($Command -ceq 'shared') { Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace\stack-parameters.json') -Text ('{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"' + $sharedVpc + '"}}') }
  if ($Command -ceq 'retire') {
    Set-HpLeases $H @()
    $files = @(Get-SrHostFiles $H)
    foreach ($f in $files[0..2]) { Write-HpFile -H $H -Path $f -Text "A made-up file of the case's.`n" }
    Write-HpFile -H $H -Path $files[3] -Text "# agentspace host agentspace; written by agentspace. Do not edit.`nHost agentspace-host.agentspace`n  User ubuntu`n"
  }
  Set-SrScenario $H $S $Aws
}
function Invoke-SrRun($H, $S, [string]$Command, [hashtable]$Extra = @{}) {
  Invoke-HpOperator -H $H -S $S -Arguments $script:SrCommands[$Command].Args -Extra $Extra -Timeout 180
}

# ---- What the stand-in saw ------------------------------------------------------------------------------------------
function Get-SrNames($Calls) { @($Calls | ForEach-Object { (Get-HpCallName $_) -creplace '^aws ', '' }) }
# The names of the sessions' values a call's environment holds, as `id1,key1,token1`.
function Get-SrSessionNames($Call) { (@($Call['envSecrets'] | Where-Object { $_ -cmatch '\A(id|key|token)[123]\z' } | Sort-Object)) -join ',' }
# True when the arguments are those wanted, a wanted `re:` text matched as a pattern.
function Test-SrArgs($Got, $Want) {
  $g = @($Got); $w = @($Want)
  if ($g.Count -ne $w.Count) { return $false }
  for ($i = 0; $i -lt $w.Count; $i++) {
    if ($w[$i].StartsWith('re:')) { if ($g[$i] -cnotmatch $w[$i].Substring(3)) { return $false } } elseif ($g[$i] -cne $w[$i]) { return $false }
  }
  $true
}
function Add-SrSequenceProblem($P, $Calls, [string[]]$Want) {
  $got = (Get-SrNames $Calls) -join ', '
  if ($got -cne ($Want -join ', ')) { $P.Add("The calls are not: $($Want -join ', '). Found: $got") }
}
# The two calls right before the stack call at $At are those that take the role, in the stack call's region.
function Add-SrTakeProblems($P, $Calls, [int]$At, [string]$Region, [string]$What) {
  if ($At -lt 2) { $P.Add("Two calls do not come before $What"); return }
  if (-not (Test-SrArgs $Calls[$At - 2]['a'] @('configure', 'get', 'role_arn', '--profile', $roleProfile))) {
    $P.Add("The second call before $What is not 'configure get role_arn --profile $roleProfile' and nothing more")
  }
  $want = @('sts', 'assume-role', '--region', $Region, '--output', 'json', '--role-arn', $roleArn, '--role-session-name', 'agentspace', '--duration-seconds', '3600')
  if (-not (Test-SrArgs $Calls[$At - 1]['a'] $want)) {
    $P.Add("The call right before $What is not sts assume-role with the design's arguments and the region $Region")
  }
}
# The call at $At holds session $N's three values, each in its own variable.
function Add-SrHeldProblems($P, $Calls, $Held, [int]$At, [int]$N, [string]$What) {
  if ((Get-SrSessionNames $Calls[$At]) -cne "id$N,key$N,token$N") { $P.Add("The environment of $What does not hold the three values of session $N and no other session's") }
  $vars = $Held[[int]$Calls[$At]['n']]
  if ($null -eq $vars) { $P.Add("No record of the variables of $What"); return }
  foreach ($pair in @(@('AWS_ACCESS_KEY_ID', 'id'), @('AWS_SECRET_ACCESS_KEY', 'key'), @('AWS_SESSION_TOKEN', 'token'))) {
    if ([string]$vars[$pair[0]] -cne "$($pair[1])$N") { $P.Add("$($pair[0]) of $What is not session $N's") }
  }
}
# No call but those at $Except holds a value of any session.
function Add-SrOthersProblems($P, $Calls, [int[]]$Except = @()) {
  for ($i = 0; $i -lt $Calls.Count; $i++) {
    if ($Except -contains $i) { continue }
    if ((Get-SrSessionNames $Calls[$i]) -ne '') { $P.Add("The environment of call $($i + 1), $(Get-HpCallName $Calls[$i]), holds a session's value") }
  }
}
# --profile is on `configure get` alone.
function Add-SrNoProfileProblems($P, $Calls) {
  foreach ($c in $Calls) {
    $name = (Get-HpCallName $c) -creplace '^aws ', ''
    if ($name -cne 'configure get' -and @($c['a']) -ccontains '--profile') { $P.Add("A call of $name holds --profile") }
  }
}
function Find-SrCalls($Calls, [string]$Name) {
  $names = @(Get-SrNames $Calls)
  for ($i = 0; $i -lt $names.Count; $i++) { if ($names[$i] -ceq $Name) { $i } }
}

# ---- The search for the sessions' values ----------------------------------------------------------------------------
# The files under the home's root $Root, but those under $Skip, that hold one of $Values as UTF-8 or UTF-16LE bytes,
# each by its path under $Root; a file that cannot be read is one too, but for the owner lock in the root itself.
function Find-SrValueFiles([string]$Root, [string]$Skip, [string[]]$Values) {
  $sep = [string][IO.Path]::DirectorySeparatorChar
  $top = [IO.Path]::GetFullPath($Root).TrimEnd($sep)
  $skipped = [IO.Path]::GetFullPath($Skip).TrimEnd($sep) + $sep
  $lock = Join-Path $top $script:ConformanceHomeLockName
  $latin = [Text.Encoding]::Latin1
  foreach ($f in @(Get-ChildItem -LiteralPath $top -Recurse -File -Force)) {
    if ($f.FullName.StartsWith($skipped, [StringComparison]::OrdinalIgnoreCase)) { continue }
    if ($f.FullName -ceq $lock) { continue }
    $name = $f.FullName.Substring($top.Length + 1)
    try {
      $stream = [IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite')
      try { $memory = [IO.MemoryStream]::new(); $stream.CopyTo($memory); $text = $latin.GetString($memory.ToArray()) } finally { $stream.Dispose() }
    } catch { "$name (not readable)"; continue }
    foreach ($v in $Values) {
      if ($text.Contains($v) -or $text.Contains($latin.GetString([Text.Encoding]::Unicode.GetBytes($v)))) { $name; break }
    }
  }
}
function Add-SrLeakProblems($P, $H, $S, $Run) {
  $values = [string[]]@($script:SrSessionValues.Values)
  if (@($values | Where-Object { $Run.Stdout.Contains($_) }).Count -gt 0) { $P.Add('Stdout holds a session''s value') }
  if (@($values | Where-Object { $Run.Stderr.Contains($_) }).Count -gt 0) { $P.Add('Stderr holds a session''s value') }
  foreach ($c in @(Get-HpCalls $S)) {
    $line = @($c['a']) -join "`n"
    if (@($values | Where-Object { $line.Contains($_) }).Count -gt 0) { $P.Add("An argument of $(Get-HpCallName $c) holds a session's value") }
  }
  foreach ($f in @(Find-SrValueFiles $H.Root (Get-HpStandInDir $H) $values)) { $P.Add("The file $f holds a session's value, or could not be searched") }
}

# The reads of agentspace-shared (#0646), exactly: a new host's deploy makes the one read of docs/operator.md, What a
# new host shares; `shared` makes its existence check before its deploy and reads the outputs after it; no other
# command reads it.
function Add-SrSharedReadProblems($P, $Calls, [string]$Command) {
  if ($Command -cne 'shared') {
    foreach ($m in (Get-HpSharedReadProblems $Calls $(if ($Command -ceq 'new') { 'Create' } else { 'None' }))) { $P.Add($m) }
    return
  }
  $reads = @($Calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq 'aws cloudformation describe-stacks' })
  if ($reads.Count -ne 2) { $P.Add("There were $($reads.Count) reads of a stack, not shared's two"); return }
  foreach ($r in $reads) {
    if ((@($r['a']) -join "`n") -cne ((Get-HpCallSharedArgs $script:SrCommands['shared'].Region) -join "`n")) { $P.Add('A read of shared is not its describe-stacks of agentspace-shared') }
  }
}

# ---- A run with the profile, as it MUST go ---------------------------------------------------------------------------
function Add-SrTakenRunProblems($P, $H, $S, $Run, [string]$Command) {
  $c = $script:SrCommands[$Command]
  $calls = @(Get-HpCalls $S)
  Add-HpRunProblems $P $Run $c.Exit
  $want = @(foreach ($name in $c.Calls) { if ($name -ceq $c.Stack) { 'configure get'; 'sts assume-role' }; $name })
  Add-SrSequenceProblem $P $calls $want
  Add-SrSharedReadProblems $P $calls $Command
  $at = @(Find-SrCalls $calls $c.Stack)
  if ($at.Count -ne 1) { $P.Add("There were $($at.Count) $($c.Stack) calls, not 1") }
  else {
    if (-not (Test-SrArgs $calls[$at[0]]['a'] @(Get-SrStackArgs $Command))) { $P.Add("$($c.Stack) does not have its arguments of Calls by command") }
    Add-SrTakeProblems $P $calls $at[0] $c.Region $c.Stack
    Add-SrHeldProblems $P $calls (Get-SrHeld $S) $at[0] 1 $c.Stack
    Add-SrOthersProblems $P $calls @($at[0])
  }
  Add-SrNoProfileProblems $P $calls
  Add-SrLeakProblems $P $H $S $Run
}

# ---- 1. With the profile ----------------------------------------------------------------------------------------------
$taken = @(
  @{ Key = 'new-host'; Command = 'new'; Say = "a new host's deploy"; Tags = 'rs1-no-session, rs3-reads-too' }
  @{ Key = 'resize'; Command = 'resize'; Say = "a resize of a host in us-east-1"; Tags = 'rs1-no-session, rs3-reads-too' }
  @{ Key = 'network'; Command = 'network'; Say = 'network -Region us-east-1'; Tags = 'rs1-no-session, rs3-reads-too' }
  @{ Key = 'shared'; Command = 'shared'; Say = 'shared -Region us-east-2'; Tags = 'rs1-no-session, rs3-reads-too' }
  @{ Key = 'retire'; Command = 'retire'; Say = 'retire of a host in us-west-2'; Tags = 'rs1-no-session, rs2-delete-plain, rs3-reads-too' }
)
foreach ($f in $taken) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${sec}: with the profile, $($f.Say) takes a session by configure get and sts assume-role, in the region of its call, right before $($script:SrCommands[$f.Command].Stack), which has its own arguments and alone holds the session's three values (plants $($f.Tags))"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SrRun $h $s $f.Command (Get-SrAws $f.Command)
    Set-SrSettings $h $profileText
    $r = Invoke-SrRun $h $s $f.Command
    $p = New-HpProblems
    Add-SrTakenRunProblems $p $h $s $r $f.Command
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'profile-home') {
  $name = "${sec}: with AWS_CONFIG_FILE unset, the profile in .aws\config under USERPROFILE is found, and a new host's deploy takes a session (plant rs1-no-session)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SrRun $h $s 'new' (Get-SrAws 'new')
    Set-SrSettings $h $profileText '.aws\config'
    $r = Invoke-SrRun $h $s 'new' -Extra @{ AWS_CONFIG_FILE = $null }
    $p = New-HpProblems
    Add-SrTakenRunProblems $p $h $s $r 'new'
    Write-HpProblems $name $p
  }
}

# ---- 2. The removal of the empty stack a full creation leaves ---------------------------------------------------------
# The stack's ID, and the events of a creation that found no capacity, newest first, stamped after the run's deploy.
$stackId = 'arn:aws:cloudformation:us-east-2:' + ('0' * 12) + ':stack/' + $stack + '/00000000-0000-0000-0000-000000000001'
function New-SrCapacityEvents {
  $stamp = [DateTime]::UtcNow.AddMinutes(10).ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
  # The comma before each row MUST stay: without it the rows would be joined into one flat list.
  $rows = @(
    , @($true, 'ROLLBACK_COMPLETE', '')
    , @($true, 'ROLLBACK_IN_PROGRESS', 'The following resource(s) failed to create: [Instance].')
    , @($false, 'CREATE_FAILED', 'Resource handler returned message: "InsufficientInstanceCapacity (made up)"')
    , @($false, 'CREATE_IN_PROGRESS', '')
    , @($true, 'CREATE_IN_PROGRESS', 'User Initiated')
  )
  $events = @(foreach ($row in $rows) {
      $e = [ordered]@{
        StackId = $stackId; LogicalResourceId = $(if ($row[0]) { $stack } else { 'Instance' })
        PhysicalResourceId = $(if ($row[0]) { $stackId } else { 'made-up-instance' })
        ResourceType = $(if ($row[0]) { 'AWS::CloudFormation::Stack' } else { 'AWS::EC2::Instance' })
        ResourceStatus = $row[1]; Timestamp = $stamp
      }
      if ($row[2]) { $e['ResourceStatusReason'] = $row[2] }
      $e
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ StackEvents = $events })
}
if (Get-Selected 'empty-stack') {
  $name = "${sec}: a creation that AWS has no host free for takes a session for its deploy and a second one of its own for the delete-stack that removes its empty stack, and no read or wait holds either (plants rs1-no-session, rs2-delete-plain, rs3-reads-too, rs9-session-kept)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Install-SrRecorder $h $s
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'creating' '' $oldTime)))
    Set-HpLeases $h @((New-HpLeaseRecord -Id '11111111-1111-4111-8111-111111111111'))
    Set-SrSettings $h $profileText
    $aws = Get-SrAws 'new'
    $byId = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Stacks = @(@{ StackId = $stackId; StackName = $stack; StackStatus = 'ROLLBACK_COMPLETE' }) })
    $aws['cloudformation describe-stacks'] = @((New-HpNoStack $stack), $byId, (New-HpNoStack $stack))
    $aws['cloudformation deploy'] = @((New-HpStep '' "A made-up refusal of this deploy.`n" 255))
    $aws['cloudformation describe-stack-events'] = @((New-SrCapacityEvents))
    $aws['cloudformation list-stack-resources'] = @((New-HpStep '{"StackResourceSummaries":[]}'))
    $aws['cloudformation delete-stack'] = @((New-HpStep ''))
    $aws['cloudformation wait'] = @((New-HpStep ''))
    Set-SrScenario $h $s $aws
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
    $calls = @(Get-HpCalls $s)
    $held = Get-SrHeld $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $deploys = @(Find-SrCalls $calls 'cloudformation deploy')
    $deletes = @(Find-SrCalls $calls 'cloudformation delete-stack')
    $takes = @(Find-SrCalls $calls 'sts assume-role')
    if ($deploys.Count -ne 1 -or $deletes.Count -ne 1) { $p.Add("There were $($deploys.Count) deploy and $($deletes.Count) delete-stack calls, not 1 of each; the calls: $((Get-SrNames $calls) -join ', ')") }
    else {
      if ($takes.Count -ne 2) { $p.Add("There were $($takes.Count) sts assume-role calls, not 2") }
      Add-SrTakeProblems $p $calls $deploys[0] 'us-east-2' 'cloudformation deploy'
      Add-SrTakeProblems $p $calls $deletes[0] 'us-east-2' 'cloudformation delete-stack'
      if (-not (Test-SrArgs $calls[$deletes[0]]['a'] @('cloudformation', 'delete-stack', '--region', 'us-east-2', '--output', 'json', '--stack-name', $stackId))) { $p.Add('delete-stack does not have its arguments of Calls by command, the stack named by its ID') }
      Add-SrHeldProblems $p $calls $held $deploys[0] 1 'cloudformation deploy'
      Add-SrHeldProblems $p $calls $held $deletes[0] 2 'cloudformation delete-stack'
      Add-SrOthersProblems $p $calls @($deploys[0], $deletes[0])
    }
    Add-SrNoProfileProblems $p $calls
    Add-SrLeakProblems $p $h $s $r
    Write-HpProblems $name $p
  }
}

# ---- 3. Without the profile -------------------------------------------------------------------------------------------
$absent = @(
  @{ Key = 'absent-none-new'; Command = 'new'; Text = ''; Say = "with no settings file, a new host's deploy" }
  @{ Key = 'absent-none-retire'; Command = 'retire'; Text = ''; Say = 'with no settings file, retire' }
  @{ Key = 'absent-other-new'; Command = 'new'; Text = $otherText; Say = "with other headers, the profile's own indented, commented out, longer, without the word profile and with a blank after its [, a new host's deploy" }
  @{ Key = 'absent-other-resize'; Command = 'resize'; Text = $otherText; Say = 'with those other headers, a resize' }
  @{ Key = 'absent-other-network'; Command = 'network'; Text = $otherText; Say = 'with those other headers, network -Region' }
  @{ Key = 'absent-other-retire'; Command = 'retire'; Text = $otherText; Say = 'with those other headers, retire' }
  @{ Key = 'absent-run-command-new'; Command = 'new'; Text = $runCommandText; Say = "with the Run Command profile alone, a new host's deploy" }
  @{ Key = 'absent-run-command-retire'; Command = 'retire'; Text = $runCommandText; Say = 'with the Run Command profile alone, retire' }
)
foreach ($f in $absent) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${sec}: $($f.Say) makes the calls it made before, with no configure get and no sts, and no session value in any environment (no plant: no plant takes a session where the settings hold no profile)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $c = $script:SrCommands[$f.Command]
    Initialize-SrRun $h $s $f.Command (Get-SrAws $f.Command)
    if ($f.Text) { Set-SrSettings $h $f.Text }
    $r = Invoke-SrRun $h $s $f.Command
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r $c.Exit
    Add-SrSequenceProblem $p $calls $c.Calls
    $at = @(Find-SrCalls $calls $c.Stack)
    if ($at.Count -eq 1 -and -not (Test-SrArgs $calls[$at[0]]['a'] @(Get-SrStackArgs $f.Command))) { $p.Add("$($c.Stack) does not have its arguments of Calls by command") }
    Add-SrOthersProblems $p $calls
    foreach ($call in $calls) { if (@($call['a']) -ccontains '--profile') { $p.Add('A call holds --profile') } }
    Write-HpProblems $name $p
  }
}

# ---- 4. A role that cannot be taken -----------------------------------------------------------------------------------
# Each way: the settings, the step of `configure get` or `sts assume-role` that differs, the reason the message gives,
# whether sts is reached, the plants of this way alone, a text that MUST NOT be shown, and whether retire runs it too.
# `Lost` marks the one way that is a lost sign-in: `sts assume-role` runs as the plain sign-in, so its words can say that
# this is lost, and then the operator's own message for it is given, and the role's line is not.
$notOfForm = 'The answer of sts assume-role is not of its form.'
$denied = 'An error occurred (AccessDenied) when calling the AssumeRole operation: conformance-marker-denied'
$expired = 'An error occurred (ExpiredToken) when calling the AssumeRole operation: the security token is expired; run aws login to sign in again'
$invalid = 'An error occurred (InvalidClientTokenId) when calling the AssumeRole operation: The security token included in the request is invalid'
$getExpired = 'A made-up failure to read the settings: the session has expired; run aws login to sign in again'
$notFound = "The config profile ($roleProfile) could not be found"
$ways = @(
  @{ Key = 'half-made'; Say = 'a half-made profile, configure get exiting 1 with nothing'; Settings = $halfText; Get = (New-HpStep '' '' 1); Sts = $null
    Reason = "The profile $roleProfile has no role_arn."; Tags = @('rs12-half-made-plain'); Retire = $true }
  @{ Key = 'get-words'; Say = 'configure get failing with words'; Get = (New-HpStep '' "`n$notFound`r`n" 255); Sts = $null; Reason = $notFound; Tags = @() }
  @{ Key = 'get-expired'; Say = 'configure get failing with words that hold expired and aws login'; Get = (New-HpStep '' "`n$getExpired`r`n" 255); Sts = $null
    Reason = $getExpired; Tags = @('rs14-get-as-sign-in'); Retire = $true }
  @{ Key = 'not-an-arn'; Say = 'a role_arn that is no ARN of a role, which the message does not show'; Get = (New-HpStep "conformance-marker-value`r`n"); Sts = $null
    Reason = "The role_arn of the profile $roleProfile is not the ARN of a role."; Tags = @(); Hidden = 'conformance-marker-value' }
  @{ Key = 'refused'; Say = 'sts assume-role refused with AccessDenied'; Sts = (New-HpStep '' "`n$denied`r`n" 254); Reason = $denied; Tags = @(); Retire = $true }
  @{ Key = 'invalid-token'; Say = 'sts assume-role refused with an invalid security token'; Sts = (New-HpStep '' "`n$invalid`r`n" 254); Reason = $invalid; Tags = @() }
  @{ Key = 'expired'; Say = 'sts assume-role failing with words that hold expired and aws login, and credentials on stdout'
    Sts = (New-HpStep (Get-SrAnswerText 1) "`n$expired`r`n" 254); Lost = $true; Tags = @('rs5-lost-sign-in-missed'); Retire = $true }
  @{ Key = 'no-stderr'; Say = 'sts assume-role failing with nothing on stderr and credentials on stdout'; Sts = (New-HpStep (Get-SrAnswerText 1) '' 254)
    Reason = 'The AWS CLI failed with exit code 254.'; Tags = @('rs7-answer-shown'); Retire = $true }
  @{ Key = 'not-json'; Say = 'an answer that is not JSON'; Sts = (New-HpStep 'A made-up answer that is not JSON.'); Reason = $notOfForm; Tags = @() }
  @{ Key = 'empty-token'; Say = 'an answer with an empty SessionToken'; Sts = (New-SrAnswer 1 @{ SessionToken = '' }); Reason = $notOfForm; Tags = @('rs11-form-unchecked'); Retire = $true }
  @{ Key = 'missing-member'; Say = 'an answer with no SecretAccessKey'; Sts = (New-SrAnswer 1 -Drop 'SecretAccessKey'); Reason = $notOfForm; Tags = @('rs11-form-unchecked') }
  @{ Key = 'spaced-member'; Say = 'an answer whose AccessKeyId holds a space'; Sts = (New-SrAnswer 1 @{ AccessKeyId = 'made up' }); Reason = $notOfForm; Tags = @() }
)
function Get-SrWayAws($Way, [string]$Command) {
  $aws = Get-SrAws $Command
  if ($Way['Get']) { $aws['configure get'] = @($Way['Get']) }
  if ($Way['Sts']) { $aws['sts assume-role'] = @($Way['Sts']) }
  $aws
}
# The role's line with its reason, once, and no lost sign-in's message, or for the lost sign-in its message once and no
# line of the role's; and the calls end with the failed step, so that no stack call was made.
function Add-SrNotTakenProblems($P, $H, $S, $Run, [string]$Command, $Way) {
  $c = $script:SrCommands[$Command]
  $calls = @(Get-HpCalls $S)
  Add-HpRunProblems $P $Run 1
  $lines = @((Get-HpLines $Run.Stderr) | ForEach-Object { $_.TrimEnd("`r") })
  $any = @($lines | Where-Object { $_.Contains('could not be taken') }).Count
  if ($Way['Lost']) {
    $message = @($lines | Where-Object { $_ -ceq $script:HpSignIn }).Count
    $named = @($lines | Where-Object { $_.Contains($signInWords) }).Count
    if ($message -ne 1 -or $named -ne 1) { $P.Add("Stderr does not hold the lost sign-in's message once and no other: $message exact, $named that name it") }
    if ($any -ne 0 -or $Run.Stdout.Contains('could not be taken')) { $P.Add('The lost sign-in is reported as the role''s failure') }
    if ($Run.Stderr.Contains($expired) -or $Run.Stdout.Contains($expired)) { $P.Add('The AWS CLI''s own words for the lost sign-in are printed') }
  } else {
    $exact = @($lines | Where-Object { $_ -ceq "$roleLine$($Way['Reason'])" }).Count
    if ($exact -ne 1 -or $any -ne 1) { $P.Add("Stderr does not hold the role's line with its reason once and no other: $exact exact, $any that name the failure") }
    if ($Run.Stderr.Contains($signInWords) -or $Run.Stdout.Contains($signInWords)) { $P.Add('The lost sign-in''s message is printed') }
  }
  $want = @(foreach ($name in $c.Calls) { if ($name -ceq $c.Stack) { break }; $name })
  $want += 'configure get'
  if (-not ($Way.ContainsKey('Sts') -and $null -eq $Way['Sts'])) { $want += 'sts assume-role' }
  Add-SrSequenceProblem $P $calls $want
  if (@(Find-SrCalls $calls $c.Stack).Count -ne 0) { $P.Add("A $($c.Stack) call was made") }
  Add-SrOthersProblems $P $calls
  if ($Way['Hidden'] -and ($Run.Stderr.Contains($Way['Hidden']) -or $Run.Stdout.Contains($Way['Hidden']))) { $P.Add('The role_arn''s value is shown') }
  Add-SrLeakProblems $P $H $S $Run
}
foreach ($f in $ways) {
  if (-not (Get-Selected "deploy-$($f.Key)")) { continue }
  $tags = (@('rs1-no-session', 'rs4-plain-retry') + @($f.Tags) + @(if (-not $f['Lost']) { 'rs8-silent-role' })) -join ', '
  $gives = if ($f['Lost']) { "the lost sign-in's message once, no line of the role's and no cloudformation deploy" } else { "the role's line with its reason once, no cloudformation deploy and no lost sign-in's message" }
  $name = "${sec}: a deploy with $($f.Say): exit 1, $gives (plants $tags)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SrRun $h $s 'new' (Get-SrWayAws $f 'new')
    Set-SrSettings $h $(if ($f['Settings']) { $f['Settings'] } else { $profileText })
    $r = Invoke-SrRun $h $s 'new'
    $p = New-HpProblems
    Add-SrNotTakenProblems $p $h $s $r 'new' $f
    Write-HpProblems $name $p
  }
}
# What a retire whose delete failed keeps: the record, but for the instance type that step 5 removes before the
# stack's calls, and the host's files.
function Add-SrKeptProblems($P, $H, $Before) {
  $rec = Get-HpRecord $H 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $hostId -or $rec['region'] -cne $script:SrCommands['retire'].Region) { $P.Add('The host''s record is not kept') }
  $files = @(Get-SrHostFiles $H)
  for ($i = 0; $i -lt $files.Count; $i++) {
    if (-not (Test-HpSameBytes (Get-HpFileBytes $files[$i]) $Before[$i])) { $P.Add("The host's file $(Split-Path -Leaf $files[$i]) is not kept as it was") }
  }
}
function Get-SrHostBytes($H) { , @(Get-SrHostFiles $H | ForEach-Object { , (Get-HpFileBytes $_) }) }
foreach ($f in @($ways | Where-Object { $_['Retire'] })) {
  if (-not (Get-Selected "retire-$($f.Key)")) { continue }
  $tags = (@('rs1-no-session', 'rs2-delete-plain', 'rs4-plain-retry') + @($f.Tags)) -join ', '
  $gives = if ($f['Lost']) { "the lost sign-in's message once, no line of the role's" } else { "the role's line with its reason once" }
  $name = "${sec}: a retire with $($f.Say): exit 1, $gives, no delete-stack, the record and the host's files kept (plants $tags)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SrRun $h $s 'retire' (Get-SrWayAws $f 'retire')
    Set-SrSettings $h $(if ($f['Settings']) { $f['Settings'] } else { $profileText })
    $before = Get-SrHostBytes $h
    $r = Invoke-SrRun $h $s 'retire'
    $p = New-HpProblems
    Add-SrNotTakenProblems $p $h $s $r 'retire' $f
    Add-SrKeptProblems $p $h $before
    Write-HpProblems $name $p
  }
}

# ---- 5. A failure inside the session ----------------------------------------------------------------------------------
$inside = 'An error occurred (ExpiredToken): the session is expired. Unable to locate credentials.'
if (Get-Selected 'inside-deploy') {
  $name = "${sec}: a deploy that fails in the session, with words that hold expired and Unable to locate credentials, is a failed deploy and not the lost sign-in (plants rs1-no-session, rs10-inside-as-sign-in)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $aws = Get-SrAws 'new'
    $aws['cloudformation deploy'] = @((New-HpStep '' "`n$inside`n" 255))
    Initialize-SrRun $h $s 'new' $aws
    Set-SrSettings $h $profileText
    $r = Invoke-SrRun $h $s 'new'
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $lines = @((Get-HpLines $r.Stderr) | ForEach-Object { $_.TrimEnd("`r") })
    if (@($lines | Where-Object { $_ -ceq $deployFailed }).Count -ne 1) { $p.Add('Stderr does not hold the failed deploy''s message once') }
    if ($r.Stderr.Contains($signInWords)) { $p.Add('The lost sign-in''s message is printed') }
    if ($r.Stderr.Contains('could not be taken')) { $p.Add('The failure is reported as the role''s') }
    $at = @(Find-SrCalls $calls 'cloudformation deploy')
    if ($at.Count -ne 1) { $p.Add("There were $($at.Count) deploy calls, not 1") }
    else { Add-SrHeldProblems $p $calls (Get-SrHeld $s) $at[0] 1 'cloudformation deploy' }
    Add-SrLeakProblems $p $h $s $r
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'inside-retire') {
  $name = "${sec}: a delete-stack that fails in the session, with those words, fails retire with the AWS CLI's text and not the lost sign-in's message, the record and the host's files kept (plants rs1-no-session, rs2-delete-plain, rs10-inside-as-sign-in)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $aws = Get-SrAws 'retire'
    $aws['cloudformation delete-stack'] = @((New-HpStep '' "`n$inside`n" 255))
    Initialize-SrRun $h $s 'retire' $aws
    Set-SrSettings $h $profileText
    $before = Get-SrHostBytes $h
    $r = Invoke-SrRun $h $s 'retire'
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $lines = @((Get-HpLines $r.Stderr) | ForEach-Object { $_.TrimEnd("`r") })
    if (@($lines | Where-Object { $_ -ceq "agentspace: $inside" }).Count -ne 1) { $p.Add('Stderr does not hold the AWS CLI''s text once') }
    if ($r.Stderr.Contains($signInWords)) { $p.Add('The lost sign-in''s message is printed') }
    $at = @(Find-SrCalls $calls 'cloudformation delete-stack')
    if ($at.Count -ne 1) { $p.Add("There were $($at.Count) delete-stack calls, not 1") }
    else { Add-SrHeldProblems $p $calls (Get-SrHeld $s) $at[0] 1 'cloudformation delete-stack' }
    Add-SrKeptProblems $p $h $before
    Add-SrLeakProblems $p $h $s $r
    Write-HpProblems $name $p
  }
}

# ---- 6. Inherited variables that would be read as the session's --------------------------------------------------------
$inheritedEnv = @{
  AWS_SECURITY_TOKEN        = $script:SrInherited['stale-security']
  AWS_CREDENTIAL_EXPIRATION = $script:SrInherited['stale-expiration']
  AWS_ACCOUNT_ID            = $script:SrInherited['stale-account']
  AWS_PROFILE               = $script:SrInherited['profile']
}
# The stack call at $At does not hold the variable, and every call but it still does, with the inherited text.
function Add-SrRemovedProblems($P, $Calls, $Held, [int]$At, [string]$Variable, [string]$Secret) {
  for ($i = 0; $i -lt $Calls.Count; $i++) {
    $vars = $Held[[int]$Calls[$i]['n']]
    if ($null -eq $vars) { $P.Add("No record of the variables of call $($i + 1)"); continue }
    if ($i -eq $At) {
      if ($vars.ContainsKey($Variable)) { $P.Add("$Variable is in the stack call's environment") }
      if (@($Calls[$i]['envSecrets']) -ccontains $Secret) { $P.Add("The text of $Variable is in the stack call's environment") }
    } elseif ([string]$vars[$Variable] -cne $Secret) { $P.Add("Call $($i + 1), $(Get-HpCallName $Calls[$i]), does not hold the inherited $Variable, so the case shows nothing for it") }
  }
}
if (Get-Selected 'inherited-deploy') {
  $token = "${sec}: an inherited AWS_SECURITY_TOKEN is not in the environment of the deploy made in a session, and is in every other call's (plants rs1-no-session, rs6-old-token-kept)"
  $expiry = "${sec}: an inherited AWS_CREDENTIAL_EXPIRATION and AWS_ACCOUNT_ID are not in the environment of the deploy made in a session, and are in every other call's (plants rs1-no-session, rs13-expiry-kept)"
  $profileKept = "${sec}: an inherited AWS_PROFILE stays in the environment of the deploy made in a session (no plant: no plant removes it)"
  Invoke-HpInHome -Name $token -Body {
    param($h, $s)
    Initialize-SrRun $h $s 'new' (Get-SrAws 'new')
    Set-SrSettings $h $profileText
    $r = Invoke-SrRun $h $s 'new' -Extra $inheritedEnv
    $calls = @(Get-HpCalls $s)
    $held = Get-SrHeld $s
    $at = @(Find-SrCalls $calls 'cloudformation deploy')
    $pt = New-HpProblems; $pe = New-HpProblems; $pp = New-HpProblems
    foreach ($p in $pt, $pe, $pp) {
      Add-HpRunProblems $p $r 1
      if ($at.Count -ne 1) { $p.Add("There were $($at.Count) deploy calls, not 1") }
    }
    if ($at.Count -eq 1) {
      Add-SrRemovedProblems $pt $calls $held $at[0] 'AWS_SECURITY_TOKEN' 'stale-security'
      Add-SrRemovedProblems $pe $calls $held $at[0] 'AWS_CREDENTIAL_EXPIRATION' 'stale-expiration'
      Add-SrRemovedProblems $pe $calls $held $at[0] 'AWS_ACCOUNT_ID' 'stale-account'
      $vars = $held[[int]$calls[$at[0]]['n']]
      if ($null -eq $vars -or [string]$vars['AWS_PROFILE'] -cne 'profile') { $pp.Add('The deploy''s environment does not hold the inherited AWS_PROFILE') }
    }
    Add-SrLeakProblems $pt $h $s $r
    Write-HpProblems $token $pt
    Write-HpProblems $expiry $pe
    Write-HpProblems $profileKept $pp
  }
}
if (Get-Selected 'inherited-retire') {
  $name = "${sec}: the delete-stack made in a session holds none of an inherited AWS_SECURITY_TOKEN, AWS_CREDENTIAL_EXPIRATION and AWS_ACCOUNT_ID, and every other call holds them (plants rs1-no-session, rs2-delete-plain, rs6-old-token-kept, rs13-expiry-kept)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SrRun $h $s 'retire' (Get-SrAws 'retire')
    Set-SrSettings $h $profileText
    $r = Invoke-SrRun $h $s 'retire' -Extra $inheritedEnv
    $calls = @(Get-HpCalls $s)
    $held = Get-SrHeld $s
    $at = @(Find-SrCalls $calls 'cloudformation delete-stack')
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if ($at.Count -ne 1) { $p.Add("There were $($at.Count) delete-stack calls, not 1") }
    else {
      Add-SrRemovedProblems $p $calls $held $at[0] 'AWS_SECURITY_TOKEN' 'stale-security'
      Add-SrRemovedProblems $p $calls $held $at[0] 'AWS_CREDENTIAL_EXPIRATION' 'stale-expiration'
      Add-SrRemovedProblems $p $calls $held $at[0] 'AWS_ACCOUNT_ID' 'stale-account'
    }
    Add-SrLeakProblems $p $h $s $r
    Write-HpProblems $name $p
  }
}

# ---- 7. The search itself ----------------------------------------------------------------------------------------------
if (Get-Selected 'search-finds') {
  $name = "${sec}: the search of every result finds a session's value planted in a file of the home, as UTF-8 and as UTF-16LE, in stdout, in stderr and in an argument, and a file that cannot be read, and passes over the stand-ins' own folder and the home's owner lock alone (no plant: it checks the check)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $value = [string]$script:SrSessionValues['token2']
    $values = [string[]]@($script:SrSessionValues.Values)
    $p = New-HpProblems
    $clean = @(Find-SrValueFiles $h.Root (Get-HpStandInDir $h) $values)
    if ($clean.Count -ne 0) { $p.Add("The search found $($clean.Count) files before anything was planted") }
    Write-HpFile -H $h -Path (Join-Path $h.UserProfile '.agentspace\planted-utf8') -Text "before $value after`n"
    Write-HpBytes -H $h -Path (Join-Path $h.UserProfile 'planted-utf16') -Bytes ([byte[]](@(0x20) + [Text.Encoding]::Unicode.GetBytes($value)))
    Write-HpFile -H $h -Path (Join-Path $s.Dir 'planted-standin') -Text $value
    # The owner lock's name in another folder, and a file held open with no sharing, are not passed over.
    Write-HpFile -H $h -Path (Join-Path $h.UserProfile $script:ConformanceHomeLockName) -Text "before $value after`n"
    $heldPath = Join-Path $h.UserProfile 'planted-held'
    Write-HpFile -H $h -Path $heldPath -Text "Nothing of a session's.`n"
    $heldOpen = [IO.File]::Open($heldPath, 'Open', 'ReadWrite', 'None')
    try { $found = @(Find-SrValueFiles $h.Root (Get-HpStandInDir $h) $values) } finally { $heldOpen.Dispose() }
    if ($found.Count -ne 4) { $p.Add("The search did not find the four planted files and no other: it found $($found.Count)") }
    foreach ($end in 'planted-utf8', 'planted-utf16', $script:ConformanceHomeLockName, 'planted-held (not readable)') {
      if (@($found | Where-Object { $_.EndsWith($end) }).Count -ne 1) { $p.Add("The search did not find $end once") }
    }
    Write-HpFile -H $h -Path (Join-Path $s.Dir 'calls.jsonl') -Text ((ConvertTo-Json -Compress -InputObject ([ordered]@{ n = 1; kind = 'aws'; a = @('sts', 'made-up', $value) })) + "`n")
    $seen = New-HpProblems
    Add-SrLeakProblems $seen $h $s ([pscustomobject]@{ Stdout = "x $value"; Stderr = "y $value" })
    if ($seen.Count -ne 6) { $p.Add("The check of a run reported $($seen.Count) problems, not 6: stdout, stderr, an argument and three files") }
    Write-HpProblems $name $p
  }
}

Exit-ConformanceRun
