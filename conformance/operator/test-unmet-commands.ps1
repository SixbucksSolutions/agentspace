#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `down`, `status` and `grow` (docs/operator.md, "down", "status",
# "grow", "AWS failures", "The AWS side"), run through the test seam (docs/operator.md, "The test seam").
# Card #0132 (E0.06-T04-S02), gap FB-25 (docs/conformance.md, "Coverage of the operator and the keeper").
#
# EXPECTED TO FAIL AGAINST THE PROTOTYPE, because it does not meet the seam: it runs the AWS CLI and
# `ssh` by fixed paths and reads none of AGENTSPACE_AWS_CMD, AGENTSPACE_SSH_CMD or AGENTSPACE_SCP_CMD
# (card #0085; docs/operator.md, "Requirements the prototype does not meet yet"). Until a build calls
# the stand-in `aws`, the file reports `FAIL ... seam not met` and checks nothing more. A rewrite MUST
# pass every result line. The result lines still say FAIL: nothing turns a FAIL into a pass.
#
# What it does, when the seam is met: it writes into a throwaway home the host registry (hosts.json), a
# stand-in `aws` that answers each call from files beside it and logs the call's arguments, and a
# stand-in `ssh` that does the same. For each command it runs the cases below and checks the AWS CLI
# calls in order with their arguments, the messages on stderr exactly, stdout, the exit code, and that
# no other program was started.
#
#   down    The one call and its message; -Quiet; the answer that is not read; a missing, empty or
#           hosts.json, one that is not valid or is a folder; the failures of the AWS CLI (the sign-in message, the CLI's own text,
#           an empty error text); a stack with no InstanceId output.
#   status  The five lines for each state and each Session Manager answer; the root volume found by
#           its device name; -Quiet; every call's failure, answers that are not JSON, members that
#           are missing or of another form, and a member that the command does not read.
#   grow    The calls and messages for a stopped host, a running host and a host in another state; the
#           10-second wait and the one ssh with its arguments; the ssh's streams passed through;
#           a failed online grow (D36); a refused volume change; -Quiet; the -GiB values; the
#           refusals of grow's arguments; the same AWS failures.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential, so a mistaken run cannot reach Terry's files or an account. Before any
# program that can reach AWS starts, the check confirms under the same environment that `aws sts
# get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running
# nothing, if it does not. The three seam variables name stand-ins in the home; `scp` is a tripwire
# that no command here may start. Every instance ID and volume ID is made up. The stand-ins never
# receive a token. A failure reason never quotes the program's output, which can hold an instance ID.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-commands.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')

$ErrorActionPreference = 'Stop'
$seamSec = 'operator.md#the-test-seam'
$id = 'i-1234567890abcdef0'
$otherId = 'i-fedcba9876543210f'
$retiredId = 'i-abcdef1234567890a'
$vol = 'vol-1234567890abcdef0'
$otherVol = 'vol-fedcba9876543210f'
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$growWaitSeconds = 10

# ---- The calls the spec gives (Calls by command). Every call passes --region us-east-2 and, for the
# ones marked JSON, --output json, in the order the spec fixes. Each is written here as its arguments
# separated by one space, and is compared with the stand-in's logged argument list element by element
# (none of the spec's arguments holds a space), so where an argument begins and ends counts. ----
$cStack = 'cloudformation describe-stacks --region us-east-2 --output json --stack-name agentspace-host-swimcoach'
$cDescribeInstances = "ec2 describe-instances --region us-east-2 --output json --instance-ids $id"
$cDescribeVolumes = "ec2 describe-volumes --region us-east-2 --output json --volume-ids $vol"
$cSsm = "ssm describe-instance-information --region us-east-2 --output json --filters Key=InstanceIds,Values=$id"
$cStop = "ec2 stop-instances --region us-east-2 --output json --instance-ids $id"
function Get-ModifyCall([long]$Size) { "ec2 modify-volume --region us-east-2 --output json --volume-id $vol --size $Size" }

# The ssh stand-in: a PowerShell 7 script that a .cmd starts, so that it sees its arguments as a
# program would. It logs each call's arguments as JSON and the time it started, then answers from
# files beside it: standard output, standard error and an exit code. It never reads its stdin.
$sshStandInScript = @'
$dir = $PSScriptRoot
New-Item -ItemType Directory -Force -Path (Join-Path $dir 'run') | Out-Null
[IO.File]::AppendAllText((Join-Path $dir 'run\ssh-args.log'), ((ConvertTo-Json -InputObject @($args) -Compress) + "`n"))
[IO.File]::AppendAllText((Join-Path $dir 'run\ssh-time.log'), ([DateTime]::UtcNow.Ticks.ToString() + "`n"))
$out = Join-Path $dir 'ans\ssh.out'
$err = Join-Path $dir 'ans\ssh.err'
$code = Join-Path $dir 'ans\ssh.code'
if (Test-Path -LiteralPath $out) { [Console]::Out.Write([IO.File]::ReadAllText($out)); [Console]::Out.Flush() }
if (Test-Path -LiteralPath $err) { [Console]::Error.Write([IO.File]::ReadAllText($err)); [Console]::Error.Flush() }
if (Test-Path -LiteralPath $code) { exit ([int]([IO.File]::ReadAllText($code).Trim())) }
exit 0
'@

# The aws stand-in: a PowerShell 7 script that a .cmd starts, so that it sees its arguments as a
# program would. It logs each call as {"t": <UTC ticks at its start>, "a": [<one element per
# argument>]}, then answers from files beside it, named for its first two arguments
# (<service>-<operation>): standard output, standard error and an exit code. It never reads its stdin.
$awsStandInScript = @'
$dir = $PSScriptRoot
$kind = 'aws'
$a = @($args | ForEach-Object { [string]$_ })
'@ + "`n" + $script:BootLookups + "`n" + @'
$line = ConvertTo-Json -Compress -InputObject @{ t = [string][DateTime]::UtcNow.Ticks; a = @($args) }
[IO.File]::AppendAllText((Join-Path $dir 'aws-args.log'), ($line + "`n"))
$k = [string]$args[0] + '-' + [string]$args[1]
$out = Join-Path $dir "ans\$k.out"
$err = Join-Path $dir "ans\$k.err"
$code = Join-Path $dir "ans\$k.code"
if (Test-Path -LiteralPath $err) { [Console]::Error.Write([IO.File]::ReadAllText($err)); [Console]::Error.Flush() }
if (Test-Path -LiteralPath $out) { [Console]::Out.Write([IO.File]::ReadAllText($out)); [Console]::Out.Flush() }
if (Test-Path -LiteralPath $code) { exit ([int]([IO.File]::ReadAllText($code).Trim())) }
exit 0
'@

# ---- Documents the stand-in `aws` answers with, as the AWS CLI prints them in JSON ----
function New-InstanceDoc {
  param(
    [string]$State = 'running',
    [string]$Type = 'm9g.xlarge',
    [string]$RootDevice = '/dev/sda1',
    # What to leave out: State, InstanceType, RootDeviceName, LaunchTime, RootMapping or Ebs.
    [string[]]$Without = @(),
    [switch]$RootFirst
  )
  $other = [ordered]@{ DeviceName = '/dev/sdb'; Ebs = [ordered]@{ VolumeId = $otherVol } }
  $root = [ordered]@{ DeviceName = $RootDevice; Ebs = [ordered]@{ VolumeId = $vol } }
  if ($Without -contains 'Ebs') { $root.Remove('Ebs') }
  $mappings = if ($RootFirst) { @($root, $other) } else { @($other, $root) }
  if ($Without -contains 'RootMapping') { $mappings = @($other) }
  $inst = [ordered]@{
    State = [ordered]@{ Name = $State }
    LaunchTime = '2020-01-01T00:00:00+00:00'
    InstanceType = $Type
    RootDeviceName = $RootDevice
    BlockDeviceMappings = $mappings
    Placement = [ordered]@{ AvailabilityZone = 'us-east-2a' }
  }
  foreach ($m in 'State', 'InstanceType', 'RootDeviceName', 'LaunchTime') { if ($Without -contains $m) { $inst.Remove($m) } }
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Reservations = @([ordered]@{ Instances = @($inst) }) })
}
function New-VolumesDoc([long]$Size = 20) {
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Volumes = @([ordered]@{ VolumeId = $vol; Size = $Size; VolumeType = 'gp3' }) })
}
function New-SsmDoc([string]$Ping = 'Online') {
  if ($Ping -eq 'none') { return '{"InstanceInformationList":[]}' }
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ InstanceInformationList = @([ordered]@{ InstanceId = $id; PingStatus = $Ping }) })
}
$stopDoc = ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ StoppingInstances = @([ordered]@{ InstanceId = $id; CurrentState = [ordered]@{ Name = 'stopping' } }) })
$modifyDoc = ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ VolumeModification = [ordered]@{ VolumeId = $vol; ModificationState = 'modifying' } })
function New-StackDoc([string[]]$OutputKeys = @('InstanceId'), [string]$Value = $id) {
  $outs = @(foreach ($k in $OutputKeys) { [ordered]@{ OutputKey = $k; OutputValue = $(if ($k -eq 'InstanceId') { $Value } else { 'unrelated' }) } })
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Stacks = @([ordered]@{ StackName = 'agentspace-host-swimcoach'; StackStatus = 'CREATE_COMPLETE'; Outputs = $outs }) })
}

# ---- The sign-in failure's texts, each of which the operator's test (docs/operator.md, "AWS
# failures") MUST read as a sign-in failure ----
$signInTexts = [ordered]@{
  'Unable to locate credentials' = "Unable to locate credentials. You can configure credentials by running `"aws login`"."
  'aws login' = "Error loading SSO Token: run aws login to refresh."
  'expired' = 'An error occurred (ExpiredToken) when calling the DescribeInstances operation: The security token included in the request is expired'
  'EXPIRED, in capitals' = 'THE TOKEN HAS EXPIRED'
}
$otherAwsText = 'An error occurred (UnauthorizedOperation) when calling the StopInstances operation: You are not authorized to perform this operation.'

$h = New-ConformanceHome
try {
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  $gate = Test-AwsUnreachable -ConformanceHome $h
  $seamName = "${seamSec}: down, status and grow run AGENTSPACE_AWS_CMD"
  if (-not $gate.Unreachable) {
    Write-ConformanceResult -Name $seamName -Status SKIPPED -Reason $gate.Reason
  } elseif (-not $program) {
    Write-ConformanceResult -Name $seamName -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'
  } else {
    # ---- The throwaway home: the stand-ins and the host registry ----
    $pwshPath = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    $aws = New-OperatorStandIn -ConformanceHome $h -Name 'aws' -Body @(
      ('"' + $pwshPath + '" -NoProfile -File "%~dp0aws-standin.ps1" %*'),
      'exit /b %ERRORLEVEL%')
    $standins = Split-Path -Parent $aws
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $standins 'aws-standin.ps1')), $awsStandInScript)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $standins 'ssh-standin.ps1')), $sshStandInScript)
    $ssh = New-OperatorStandIn -ConformanceHome $h -Name 'ssh' -Body @(
      ('"' + $pwshPath + '" -NoProfile -File "%~dp0ssh-standin.ps1" %*'),
      'exit /b %ERRORLEVEL%')
    $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
    $env0 = @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_SSH_CMD = $ssh; AGENTSPACE_SCP_CMD = $trip['AGENTSPACE_SCP_CMD'] }
    $scpLog = Join-Path $standins 'scp-tripwire-calls.log'
    $ansDir = Join-Path $standins 'ans'
    # The host registry (docs/state.md, The host registry; D45): hosts.json, whose record of swimcoach's
    # host (D128, an ordinary host) holds the instance ID, replaces the retired instance-ID cache,
    # instance-id.json, which no v0.07 program reads.
    $hostsFile = Join-Path $h.UserProfile '.agentspace\hosts.json'
    $hostsJson = '{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":"' + $id + '"}]}' + "`n"
    $retiredFile = Join-Path $h.UserProfile '.agentspace\instance-id.json'
    $retiredJson = '{"version":0,"instance_id":"' + $retiredId + '"}'

    # ---- Helpers ----
    function Reset-Case {
      foreach ($f in Get-ChildItem -LiteralPath $standins -Filter '*.log' -File -ErrorAction SilentlyContinue) {
        Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $f.FullName) -Force
      }
      foreach ($d in 'ans', 'run') {
        $p = Join-Path $standins $d
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $p) -Recurse -Force }
        New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $p) | Out-Null
      }
      # The registry of every case holds swimcoach's record with the made-up instance ID, unless the case
      # replaces it; the retired cache is absent unless the case writes it.
      foreach ($f in $hostsFile, $retiredFile) {
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $f) -Recurse -Force }
      }
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $hostsFile), $hostsJson)
    }
    # Sets the answer of one call, or of the ssh ($Key 'ssh'): standard output, standard error, exit code.
    # What is not given is written empty, so that nothing is left of an earlier answer. An exit code stays until another is given.
    function Set-Answer([string]$Key, [string]$Out = '', [string]$Err = '', $Code = $null) {
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir "$Key.out")), $Out)
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir "$Key.err")), $Err)
      if ($null -ne $Code) { [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir "$Key.code")), [string]$Code) }
    }
    # The answers of a healthy host: every call succeeds with a document of the form the spec reads.
    function Set-Healthy {
      param([string]$State = 'running', [string]$Ping = 'Online', [long]$Size = 20, [switch]$RootFirst)
      Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -State $State -RootFirst:$RootFirst)
      Set-Answer 'ec2-describe-volumes' -Out (New-VolumesDoc $Size)
      Set-Answer 'ssm-describe-instance-information' -Out (New-SsmDoc $Ping)
      Set-Answer 'ec2-stop-instances' -Out $stopDoc
      Set-Answer 'ec2-modify-volume' -Out $modifyDoc
      # Read by grow for whether the stack changes (D252 A8), and by a command whose record holds no ID.
      Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc)
      Set-Answer 'ssh' -Out '' -Err '' -Code 0
    }
    # The AWS CLI calls the stand-in logged, in order: Args (one element per argument, as the stand-in
    # received it), Text (the arguments joined by one space, for a message and a match) and Ticks (the
    # UTC time the stand-in started).
    function Get-AwsCalls {
      $log = Join-Path $standins 'aws-args.log'
      if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return @() }
      @(Get-Content -LiteralPath $log | Where-Object { $_.Trim() -ne '' } | ForEach-Object {
          $o = ConvertFrom-Json -InputObject $_
          $a = @($o.a | ForEach-Object { [string]$_ })
          [pscustomobject]@{ Args = $a; Text = ($a -join ' '); Ticks = [long]$o.t }
        })
    }
    function Get-SshCalls {
      $log = Join-Path $standins 'run\ssh-args.log'
      if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return @() }
      @(Get-Content -LiteralPath $log | Where-Object { $_.Trim() -ne '' })
    }
    # A failure reason names the line that differs and quotes the spec's text, never the program's.
    function Compare-Stream([string]$What, [string]$Got, [string]$Want) {
      if ($Got -ceq $Want) { return $null }
      $g = $Got -split "`n"
      $w = $Want -split "`n"
      for ($i = 0; $i -lt [Math]::Max($g.Count, $w.Count); $i++) {
        $a = if ($i -lt $g.Count) { $g[$i] } else { $null }
        $b = if ($i -lt $w.Count) { $w[$i] } else { $null }
        if ($a -cne $b) {
          if ($null -eq $b) { return "$What has more lines than the spec's $($w.Count - 1)" }
          if ($null -eq $a) { return "$What stops before line $($i + 1), which is '$b'" }
          if ($a.Contains("`r")) { return "$What line $($i + 1) holds a carriage return" }
          return "$What line $($i + 1) is not '$b'"
        }
      }
      "$What differs from the spec's text"
    }
    # Runs one case and reports it. $Expect: Exit, Stdout, Stderr (exact text), Calls (the AWS CLI calls,
    # in order, exactly), SshCalls (a count), and Check (a scriptblock that returns more problems).
    function Test-Case {
      param(
        [Parameter(Mandatory)][string]$Name,
        [Parameter(Mandatory)][string[]]$Arguments,
        [Parameter(Mandatory)][hashtable]$Expect,
        [scriptblock]$Setup = { Set-Healthy },
        [hashtable]$Environment = @{},
        [int]$Timeout = 120
      )
      try {
        Reset-Case
        & $Setup
        $started = [DateTime]::UtcNow
        $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments $Arguments -Environment ($env0 + $Environment) -TimeoutSeconds $Timeout
        $p = [System.Collections.Generic.List[string]]::new()
        if ($r.TimedOut) { $p.Add('It timed out') }
        elseif ($r.ExitCode -ne $Expect.Exit) { $p.Add("Exit $($r.ExitCode), not $($Expect.Exit)") }
        $stdout = if ($Expect.ContainsKey('Stdout')) { $Expect.Stdout } else { '' }
        $x = Compare-Stream 'Stdout' $r.Stdout $stdout
        if ($x) { $p.Add($x) }
        if ($Expect.ContainsKey('Stderr')) {
          $x = Compare-Stream 'Stderr' $r.Stderr $Expect.Stderr
          if ($x) { $p.Add($x) }
        }
        if ($r.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
        $calls = @(Get-AwsCalls)
        if ($Expect.ContainsKey('Calls')) {
          $want = @($Expect.Calls)
          if ($calls.Count -ne $want.Count) { $p.Add("The AWS CLI was called $($calls.Count) times, not $($want.Count)") }
          for ($i = 0; $i -lt [Math]::Min($calls.Count, $want.Count); $i++) {
            # The argument lists are compared element by element: an argument split or joined differently fails.
            $wantArgs = @($want[$i] -split ' ')
            $same = ($calls[$i].Args.Count -eq $wantArgs.Count)
            for ($j = 0; $same -and $j -lt $wantArgs.Count; $j++) { if ($calls[$i].Args[$j] -cne $wantArgs[$j]) { $same = $false } }
            if (-not $same) { $p.Add("AWS CLI call $($i + 1) is not '$($want[$i])'"); break }
          }
        }
        $wantSsh = if ($Expect.ContainsKey('SshCalls')) { $Expect.SshCalls } else { 0 }
        $sshCalls = @(Get-SshCalls)
        if ($sshCalls.Count -ne $wantSsh) { $p.Add("ssh was started $($sshCalls.Count) times, not $wantSsh") }
        if ((Get-StandInCallCount -Log $scpLog) -gt 0) { $p.Add('scp was started') }
        if ($Expect.ContainsKey('Check')) { foreach ($m in @(& $Expect.Check $r $started)) { if ($m) { $p.Add($m) } } }
        if ($p.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
        else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($p -join '; ')) }
      } catch {
        $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
        Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
      }
    }
    function Join-Lines([string[]]$Lines) { ($Lines -join "`n") + "`n" }

    # ---- The seam: until the stand-in `aws` is called, nothing below can be shown ----
    Reset-Case
    Set-Healthy
    $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments @('down', '-Host', 'swimcoach') -Environment $env0 -TimeoutSeconds 120
    if (@(Get-AwsCalls).Count -eq 0) {
      Write-ConformanceResult -Name $seamName -Status FAIL -Reason 'seam not met (AGENTSPACE_AWS_CMD was not used)'
    } else {
      Write-ConformanceResult -Name $seamName -Status PASS

      # ============================ down ============================
      $s = 'operator.md#down'
      Test-Case "${s}: asks EC2 to stop the instance and prints Stopping <id>. on stderr, with nothing on stdout, exit 0" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = @($cStop) }
      Test-Case "${s}: -Quiet prints no message, and still asks EC2 to stop the instance" @('down', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 0; Stderr = ''; Calls = @($cStop) }
      Test-Case "${s}: asks whatever state the instance is in, so a stopped instance is stopped with no describe call first" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = @($cStop) } -Setup {
        Set-Healthy -State 'stopped'
      }
      Test-Case "${s}: the answer of ec2 stop-instances is not read beyond its exit code (AWS side, What is read from each answer)" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Out 'not json at all'
      }
      Test-Case "${s}: starts no ssh, scp or start request" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Calls = @($cStop); SshCalls = 0; Check = { param($r, $t) if ((@(Get-AwsCalls) | Where-Object { $_.Text -match 'start-instances|describe-' }).Count -gt 0) { 'A call other than the stop was made' } } }
      Test-Case "${s}: a failed stop prints no Stopping line, only the failure, exit 1 (AWS failures)" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Err $otherAwsText -Code 254
      }
      foreach ($k in $signInTexts.Keys) {
        $text = $signInTexts[$k]
        Test-Case "operator.md#aws-failures: down, a failure whose text holds '$k' prints exactly the sign-in message, exit 1, nothing on stdout" @('down', '-Host', 'swimcoach') @{
          Exit = 1; Stderr = "$signIn`n"; Calls = @($cStop) } -Setup {
          Set-Healthy
          Set-Answer 'ec2-stop-instances' -Err $text -Code 255
        }
      }
      Test-Case "operator.md#aws-failures: down, any other failure is agentspace: and the CLI's own error text, trimmed" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Err "`n  $otherAwsText  `n`n" -Code 254
      }
      Test-Case "operator.md#aws-failures: down, the error text is the CLI's stderr, even when its stdout holds text too" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Out 'words on stdout' -Err $otherAwsText -Code 254
      }
      Test-Case "operator.md#aws-failures: down, when stderr is empty the error text is the CLI's stdout" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: words on stdout`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Out "words on stdout`n" -Code 254
      }
      Test-Case "operator.md#aws-failures: down, when both are empty the message is The AWS CLI failed with exit code <n>." @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: The AWS CLI failed with exit code 3.`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Code 3
      }
      Test-Case "operator.md#aws-failures: down -Quiet still prints a failure" @('down', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-stop-instances' -Err $otherAwsText -Code 254
      }

      # ---- The host registry's record of swimcoach's host, as down reads and writes its instance ID ----
      # Cases written from operator.md, "The host registry, as the operator uses it", "Laptop files" and
      # state.md, "The host registry" and "The instance ID" (D45, D128): a missing hosts.json reads as no
      # records and nothing writes it; a file that is not valid fails the command and is never repaired; a
      # record's instance ID is cached from its stack's InstanceId output.
      $hr = 'operator.md#the-host-registry-as-the-operator-uses-it'
      $st = 'state.md#the-host-registry'
      $ls = 'operator.md#laptop-files'
      $stackCalls = @($cStack, $cStop)
      $otherCreating = '{"project":"other","stack":"agentspace-host-other","state":"creating","last_attempt_at":"2026-01-01T00:00:00Z"}'
      $otherReady = '{"project":"another","stack":"agentspace-host-another","state":"ready","instance_id":"' + $otherId + '"}'
      # What a valid registry reads and a writer writes (state.md, Its bytes): swimcoach's record first, each
      # record's members in the table's order, compact, one LF at the end. -Records are other records, as text.
      function Get-HostsBytes([string]$BoxId = $null, [string[]]$Records = @()) {
        $box = '{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"' + $(if ($BoxId) { ',"instance_id":"' + $BoxId + '"' } else { '' }) + '}'
        [Text.Encoding]::UTF8.GetBytes('{"version":0,"hosts":[' + ((@($box) + $Records) -join ',') + ']}' + "`n")
      }
      # Two byte arrays are the same bytes, an empty one or $null included.
      function Get-Base64($Bytes) { if ($null -eq $Bytes) { '' } else { [Convert]::ToBase64String([byte[]]$Bytes) } }
      function Compare-Bytes($A, $B) { (Get-Base64 $A) -ceq (Get-Base64 $B) }
      function Set-HostsFile($Bytes) {
        if ($null -eq $Bytes) { $Bytes = [byte[]]@() }
        [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $hostsFile), [byte[]]$Bytes)
      }
      function Remove-HostsFile {
        Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $hostsFile) -Recurse -Force
      }
      # The file holds exactly the bytes in $Want, which $What describes.
      $wantsBytes = {
        param($Want, $What)
        if (-not (Test-Path -LiteralPath $hostsFile -PathType Leaf)) { return 'No hosts.json was written' }
        if (-not (Compare-Bytes ([IO.File]::ReadAllBytes($hostsFile)) $Want)) { return "hosts.json is not $What, as UTF-8 without a byte order mark, compact, with one LF at the end" }
      }
      $boxIdCheck = { param($r, $t) & $wantsBytes (Get-HostsBytes -BoxId $id) "swimcoach's record holding the stack's InstanceId output and nothing else" }
      $noHostsWritten = { param($r, $t) if (Test-Path -LiteralPath $hostsFile) { 'A hosts.json was written' } }
      # swimcoach's record with no ID, which a command that fails before any change leaves as it was.
      $hostsUnchanged = { param($r, $t) if (-not (Test-Path -LiteralPath $hostsFile -PathType Leaf)) { return 'The registry is gone' }; if (-not (Compare-Bytes ([IO.File]::ReadAllBytes($hostsFile)) (Get-HostsBytes))) { 'The registry was changed' } }

      # A missing file reads as a registry with no records (D128, which ends D45's seed): no project has a
      # host, swimcoach included, so the command is refused before any AWS call and writes nothing.
      Test-Case "${hr}: with no hosts.json, down -Host swimcoach is refused with the no-host message: no AWS call, and no hosts.json is written (plant R3-missing-file-is-empty)" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: Project 'swimcoach' has no host; provision -Host swimcoach makes one.`n"; Calls = @(); Check = $noHostsWritten } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc @('Other', 'InstanceId'))
        Remove-HostsFile
      }
      Test-Case "${st}: a read never changes the registry, so a command that fails before any change leaves swimcoach's record as it was (the stack has no InstanceId output)" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: Stack 'agentspace-host-swimcoach' has no InstanceId output.`n"; Calls = @($cStack)
        Check = { param($r, $t) if (-not (Test-Path -LiteralPath $hostsFile -PathType Leaf)) { return 'The registry is gone' }; if (-not (Compare-Bytes ([IO.File]::ReadAllBytes($hostsFile)) (Get-HostsBytes))) { 'The registry was changed' } } } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc @('Other'))
        Set-HostsFile (Get-HostsBytes)
      }
      Test-Case "${hr}: swimcoach's record without an instance ID has it read from the stack and written into that record, changing nothing else" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = $stackCalls; Check = $boxIdCheck } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc)
        Set-HostsFile (Get-HostsBytes)
      }
      Test-Case "${hr}: the write of swimcoach's instance ID leaves every other record's members and values as they were read, and the order of the records" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = $stackCalls
        Check = { param($r, $t) & $wantsBytes (Get-HostsBytes -BoxId $id -Records @($otherCreating, $otherReady)) "swimcoach's record with its instance ID and both other records as they were" } } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc)
        Set-HostsFile (Get-HostsBytes -Records @($otherCreating, $otherReady))
      }
      Test-Case "${hr}: a record that holds its instance ID is read without a call to the stack, and without a write, and another host's ID is not swimcoach's" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = @($cStop)
        Check = { param($r, $t) & $wantsBytes (Get-HostsBytes -BoxId $id -Records @($otherReady)) 'the file as it was' } } -Setup {
        Set-Healthy
        Set-HostsFile (Get-HostsBytes -BoxId $id -Records @($otherReady))
      }
      Test-Case "${st}: a reader accepts a leading byte order mark and any amount of JSON whitespace (Its bytes)" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = @($cStop) } -Setup {
        Set-Healthy
        $pretty = "`r`n  {`r`n    `"version`" : 0 ,`r`n    `"hosts`" : [ { `"project`" : `"swimcoach`" , `"stack`" : `"agentspace-host-swimcoach`" , `"state`" : `"ready`" , `"instance_id`" : `"$id`" } ]`r`n  }`r`n"
        Set-HostsFile ([byte[]](@(0xEF, 0xBB, 0xBF) + [Text.Encoding]::UTF8.GetBytes($pretty)))
      }
      Test-Case "${ls}: the retired instance-ID cache is not read, written or removed, and nothing migrates from it: with swimcoach's record holding no ID, down reads the stack" @('down', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = "Stopping $id.`n"; Calls = $stackCalls
        Check = {
          param($r, $t)
          & $boxIdCheck $r $t
          if (-not (Test-Path -LiteralPath $retiredFile -PathType Leaf)) { 'The retired cache was removed' }
          elseif (-not (Compare-Bytes ([IO.File]::ReadAllBytes($retiredFile)) ([Text.Encoding]::UTF8.GetBytes($retiredJson)))) { 'The retired cache was changed' }
        } } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc)
        Set-HostsFile (Get-HostsBytes)
        [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $retiredFile), $retiredJson)
      }
      Test-Case "${hr}: an InstanceId output that is not an instance ID fails with Stack 'agentspace-host-swimcoach' has no InstanceId output. and leaves the registry as it was" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: Stack 'agentspace-host-swimcoach' has no InstanceId output.`n"; Calls = @($cStack); Check = $hostsUnchanged } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out (New-StackDoc -Value 'not an instance')
        Set-HostsFile (Get-HostsBytes)
      }
      Test-Case "${hr}: a stack that does not exist fails with agentspace: and the CLI's error text, nothing is stopped and nothing is written" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-swimcoach does not exist`n"; Calls = @($cStack); Check = $hostsUnchanged } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Err 'An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-swimcoach does not exist' -Code 254
        Set-HostsFile (Get-HostsBytes)
      }
      Test-Case "${hr}: an answer of cloudformation describe-stacks that is not JSON fails with Unexpected answer from cloudformation describe-stacks: not JSON., and nothing is written" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: Unexpected answer from cloudformation describe-stacks: not JSON.`n"; Calls = @($cStack); Check = $hostsUnchanged } -Setup {
        Set-Healthy
        Set-Answer 'cloudformation-describe-stacks' -Out 'not json'
        Set-HostsFile (Get-HostsBytes)
      }

      # ---- A hosts.json that is not valid fails the command and is never repaired (state.md, The host
      # registry; operator.md, The host registry, as the operator uses it) ----
      # The message names the file and one reason: agentspace: The host registry <path> cannot be read:
      # <reason>. The path is the file's full path, as the home gave it to the program or in its long
      # form (a short 8.3 folder name in %TEMP% is spelled out there). The reason is not fixed by the
      # spec, so it is checked only for being there, on one line.
      $registryFailureCheck = {
        param($r, $t)
        $m = [regex]::Match($r.Stderr, '^agentspace: The host registry (.+?) cannot be read: (.+)\.\n$')
        if (-not $m.Success) { return 'Stderr is not agentspace: The host registry <path> cannot be read: <reason>.' }
        $longForm = Assert-ConformancePath -ConformanceHome $h -Path $hostsFile
        if ($m.Groups[1].Value -ine $hostsFile -and $m.Groups[1].Value -ine $longForm) { return 'The path in the message is not the registry''s full path' }
        if ($m.Groups[2].Value.Trim() -eq '') { return 'The message gives no reason' }
      }
      $box = '{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}'
      $notValid = @(
        @{ N = 'empty'; T = '' }
        @{ N = 'only whitespace'; T = "  `n" }
        @{ N = 'not JSON'; T = 'not json {' }
        @{ N = 'JSON that does not match its schema (no hosts)'; T = '{"version":0}' }
        @{ N = 'of a version other than 0'; T = '{"version":1,"hosts":[' + $box + ']}' }
        @{ N = 'holding two records for one project (rule 1)'; T = '{"version":0,"hosts":[' + $box + ',' + $otherCreating + ',' + $otherCreating + ']}' }
        @{ N = 'holding a record whose stack names another project than its own (rule 2)'; T = '{"version":0,"hosts":[' + $box + ',{"project":"other","stack":"agentspace-host-swimcoach","state":"creating"}]}' }
        @{ N = 'holding a null instance_id, which is never accepted'; T = '{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":null}]}' }
        @{ N = 'holding an instance_id that is not an instance ID'; T = '{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":"not an instance"}]}' }
        @{ N = 'holding a member the record does not have'; T = '{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","note":"x"}]}' }
        @{ N = 'holding a record that names one member twice'; T = '{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","state":"ready"}]}' }
        @{ N = 'holding a last_attempt_at that names no real instant'; T = '{"version":0,"hosts":[' + $box + ',{"project":"other","stack":"agentspace-host-other","state":"creating","last_attempt_at":"2026-02-30T00:00:00Z"}]}' }
        @{ N = 'bytes that are not valid UTF-8'; B = [byte[]](0x7B, 0xFF, 0xFE, 0x7D) }
      )
      foreach ($bad in $notValid) {
        $badBytes = if ($bad.ContainsKey('B')) { , $bad.B } else { , [Text.Encoding]::UTF8.GetBytes($bad.T) }
        Test-Case "${hr}: a hosts.json that is $($bad.N) fails the command with the registry's message, exit 1, before any AWS call, and the file is left as it is" @('down', '-Host', 'swimcoach') @{
          Exit = 1; Calls = @()
          Check = {
            param($r, $t)
            & $registryFailureCheck $r $t
            if (-not (Test-Path -LiteralPath $hostsFile -PathType Leaf)) { 'The file was removed' }
            elseif (-not (Compare-Bytes ([IO.File]::ReadAllBytes($hostsFile)) $badBytes)) { 'The file was repaired or changed' }
            if (@(Get-ChildItem -LiteralPath (Split-Path -Parent $hostsFile) -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'hosts.json.*' }).Count -gt 0) { 'A temporary file was left beside it' }
          } } -Setup {
          Set-Healthy
          Set-HostsFile $badBytes
        }
      }
      Test-Case "${st}: something at hosts.json that is not a file (a folder) is a file that is not valid, not a missing one: the same failure, exit 1, no AWS call, and nothing written" @('down', '-Host', 'swimcoach') @{
        Exit = 1; Calls = @()
        Check = {
          param($r, $t)
          & $registryFailureCheck $r $t
          if (-not (Test-Path -LiteralPath $hostsFile -PathType Container)) { 'The folder at the registry''s path was removed or replaced' }
        } } -Setup {
        Set-Healthy
        Remove-HostsFile
        New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $hostsFile) | Out-Null
      }

      # ============================ status ============================
      $s = 'operator.md#status'
      $statusLines = {
        param([string]$State = 'running', [string]$Type = 'm9g.xlarge', [long]$Size = 20, [string]$Ssm = 'online', [string]$Volume = $vol)
        Join-Lines @("Hostname  architect", "Instance  $id", "State     $State", "Type      $Type", "Disk      $Size GiB gp3 ($Volume)", "SSM       $Ssm")
      }
      $callsRunning = @($cDescribeInstances, $cDescribeVolumes, $cSsm)
      $callsNoSsm = @($cDescribeInstances, $cDescribeVolumes)
      Test-Case "${s}: a running host whose agent is Online prints the hostname and five instance lines on stderr, SSM online, with nothing on stdout, exit 0" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines); Calls = $callsRunning }
      Test-Case "${s}: the calls are describe-instances, describe-volumes for the root volume, then ssm describe-instance-information" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Calls = $callsRunning }
      Test-Case "${s}: a running host whose agent is not Online (ConnectionLost) shows SSM not yet" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines -Ssm 'not yet'); Calls = $callsRunning } -Setup { Set-Healthy -Ping 'ConnectionLost' }
      Test-Case "${s}: a running host with an empty InstanceInformationList shows SSM not yet" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines -Ssm 'not yet'); Calls = $callsRunning } -Setup { Set-Healthy -Ping 'none' }
      foreach ($state in 'stopped', 'pending', 'stopping', 'shutting-down', 'terminated') {
        $stateName = $state
        Test-Case "${s}: a $state host shows SSM - and asks Session Manager nothing" @('status', '-Host', 'swimcoach') @{
          Exit = 0; Stderr = (& $statusLines -State $stateName -Ssm '-'); Calls = $callsNoSsm } -Setup { Set-Healthy -State $stateName -Ping 'Online' }
      }
      Test-Case "${s}: the type line is the instance type, and the disk line the root volume's size and ID" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines -Type 'm9g.4xlarge' -Size 64); Calls = $callsRunning } -Setup {
        Set-Healthy -Size 64
        Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -Type 'm9g.4xlarge')
      }
      Test-Case "${s}: the root volume is the one attached at RootDeviceName, when it is listed after another" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines); Calls = $callsRunning }
      Test-Case "${s}: the root volume is the one attached at RootDeviceName, when it is listed before another" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines); Calls = $callsRunning } -Setup { Set-Healthy -RootFirst }
      Test-Case "${s}: -Quiet still prints the hostname and five instance lines" @('status', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 0; Stderr = (& $statusLines); Calls = $callsRunning }
      Test-Case "${s}: never starts the host, and starts no ssh" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Calls = $callsRunning; Check = { param($r, $t) if ((@(Get-AwsCalls) | Where-Object { $_.Text -match 'start-instances|stop-instances|modify-volume' }).Count -gt 0) { 'A call that changes the host was made' } } }
      Test-Case "${s}: a launch time that is missing does not fail it, since it does not read LaunchTime (AWS side, FB-08)" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines); Calls = $callsRunning } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -Without 'LaunchTime')
      }
      Test-Case "${s}: a launch time that is not a time does not fail it" @('status', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (& $statusLines); Calls = $callsRunning } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Out ((New-InstanceDoc) -replace '2020-01-01T00:00:00\+00:00', 'yesterday')
      }

      # ---- status: failures, in each call ----
      # The five lines print only once every call they need has succeeded, and a failed call prints its
      # failure line alone, never a partial report before it (operator.md#status, architect, 2026-11-19,
      # for E0.06-T04-S02): so each of these cases expects the failure line as the whole of stderr.
      $sSignIn = 'operator.md#aws-failures: status'
      Test-Case "${sSignIn}, a sign-in failure of the first call prints exactly the sign-in message, exit 1, nothing on stdout" @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "$signIn`n"; Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Err $signInTexts['Unable to locate credentials'] -Code 255
      }
      Test-Case "${sSignIn}, a failed describe-instances is agentspace: and the CLI's text, and nothing more is called" @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Err $otherAwsText -Code 254
      }
      Test-Case "${sSignIn}, a failed describe-volumes ends the command at once, with no ssm call and no line printed" @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = $callsNoSsm } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Err $otherAwsText -Code 254
      }
      Test-Case "${sSignIn}, a failed ssm describe-instance-information fails the command, and no line is printed" @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = $callsRunning } -Setup {
        Set-Healthy
        Set-Answer 'ssm-describe-instance-information' -Err $otherAwsText -Code 254
      }
      Test-Case "${sSignIn}, a sign-in failure of the ssm call prints exactly the sign-in message" @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "$signIn`n"; Calls = $callsRunning } -Setup {
        Set-Healthy
        Set-Answer 'ssm-describe-instance-information' -Err $signInTexts['expired'] -Code 255
      }
      Test-Case "${sSignIn}, an empty error text is The AWS CLI failed with exit code <n>." @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: The AWS CLI failed with exit code 2.`n"; Calls = $callsNoSsm } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Code 2
      }
      Test-Case "${sSignIn}, -Quiet still prints a failure" @('status', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Err $otherAwsText -Code 254
      }

      # ---- status: answers that are not what the spec reads (AWS side, What is read from each answer) ----
      $u = 'operator.md#the-aws-side'
      $member = 'Reservations[0].Instances[0]'
      $unexpected = { param([string]$Call, [string]$Why) "agentspace: Unexpected answer from ${Call}: $Why.`n" }
      Test-Case "${u}: describe-instances that is not JSON fails with Unexpected answer from ec2 describe-instances: not JSON." @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-instances' 'not JSON'); Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Out 'this is not json'
      }
      Test-Case "${u}: describe-volumes that is not JSON fails with Unexpected answer from ec2 describe-volumes: not JSON." @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-volumes' 'not JSON'); Calls = $callsNoSsm } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Out 'this is not json'
      }
      Test-Case "${u}: ssm describe-instance-information that is not JSON fails with Unexpected answer from ssm describe-instance-information: not JSON." @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ssm describe-instance-information' 'not JSON'); Calls = $callsRunning } -Setup {
        Set-Healthy
        Set-Answer 'ssm-describe-instance-information' -Out 'this is not json'
      }
      foreach ($missing in @(
          @{ W = 'State'; M = "$member.State.Name" },
          @{ W = 'InstanceType'; M = "$member.InstanceType" },
          @{ W = 'RootDeviceName'; M = "$member.RootDeviceName" },
          @{ W = 'RootMapping'; M = "$member.BlockDeviceMappings[].Ebs.VolumeId" },
          @{ W = 'Ebs'; M = "$member.BlockDeviceMappings[].Ebs.VolumeId" })) {
        $without = $missing.W
        $wantMember = $missing.M
        Test-Case "${u}: status, describe-instances with no $without fails with Unexpected answer from ec2 describe-instances: no $wantMember." @('status', '-Host', 'swimcoach') @{
          Exit = 1; Stderr = (& $unexpected 'ec2 describe-instances' "no $wantMember"); Calls = @($cDescribeInstances) } -Setup {
          Set-Healthy
          Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -Without $without)
        }
      }
      Test-Case "${u}: status, describe-volumes with no Volumes[0].Size fails with Unexpected answer from ec2 describe-volumes: no Volumes[0].Size." @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-volumes' 'no Volumes[0].Size'); Calls = $callsNoSsm } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Out '{"Volumes":[{"VolumeId":"vol-1234567890abcdef0"}]}'
      }
      Test-Case "${u}: status, describe-volumes with a Size that is not a number fails the same way" @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-volumes' 'no Volumes[0].Size'); Calls = $callsNoSsm } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Out '{"Volumes":[{"Size":"twenty"}]}'
      }
      Test-Case "${u}: status, an ssm answer whose first element has no PingStatus fails with Unexpected answer from ssm describe-instance-information: no InstanceInformationList[0].PingStatus." @('status', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ssm describe-instance-information' 'no InstanceInformationList[0].PingStatus'); Calls = $callsRunning } -Setup {
        Set-Healthy
        Set-Answer 'ssm-describe-instance-information' -Out '{"InstanceInformationList":[{"InstanceId":"i-1234567890abcdef0"}]}'
      }

      # ============================ grow ============================
      $s = 'operator.md#grow'
      $growMsg1 = { param([long]$From = 20, [long]$To = 22) "Growing $vol from $From to $To GiB (AWS allows four changes of a volume in 24 hours, each once the one before has completed)..." }
      $boot = 'The filesystem grows on its own at next boot.'
      $online = 'Growing the filesystem online...'
      $failedOnline = { param([long]$To = 22) "agentspace: Growing the filesystem online failed; the volume is already $To GiB, and the filesystem grows on its own at next boot." }
      $growCalls = { param([long]$To = 22) @($cDescribeInstances, $cStack, $cDescribeVolumes, (Get-ModifyCall $To)) }
      $dfOut = "Filesystem      Size  Used Avail Use% Mounted on`n/dev/root        22G  6.1G   16G  28% /`n"
      $remoteErr = "remote-step-stderr-line`n"

      Test-Case "${s}: a stopped host has its volume read and changed by the default 2 GiB, and prints that it grows its filesystem at next boot" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1), $boot)); Calls = (& $growCalls) } -Setup { Set-Healthy -State 'stopped' }
      Test-Case "${s}: a stopped host starts no ssh and does not start the host" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Calls = (& $growCalls); SshCalls = 0
        Check = { param($r, $t) if ((@(Get-AwsCalls) | Where-Object { $_.Text -match 'start-instances|ssm' }).Count -gt 0) { 'The host was started or asked about' } } } -Setup { Set-Healthy -State 'stopped' }
      Test-Case "${s}: -GiB 5 adds 5 to the size the volume has" @('grow', '-Host', 'swimcoach', '-GiB', '5') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1 -To 25), $boot)); Calls = (& $growCalls -To 25) } -Setup { Set-Healthy -State 'stopped' }
      Test-Case "${s}: <new> is the volume's own size plus <n>, not a fixed size (a 31 GiB volume grows to 33)" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1 -From 31 -To 33), $boot)); Calls = (& $growCalls -To 33) } -Setup { Set-Healthy -State 'stopped' -Size 31 }
      Test-Case "${s}: -GiB +3 is a decimal integer with a plus sign, and adds 3" @('grow', '-Host', 'swimcoach', '-GiB', '+3') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1 -To 23), $boot)); Calls = (& $growCalls -To 23) } -Setup { Set-Healthy -State 'stopped' }
      Test-Case "${s}: -GiB -1 gives -GiB the value -1, which grow refuses as less than 1 (D61), with no AWS call" @('grow', '-Host', 'swimcoach', '-GiB', '-1') @{
        Exit = 1; Stderr = "agentspace: -GiB MUST be 1 or more for grow, not '-1'.`n"; Calls = @() }
      Test-Case "${s}: the parameter names are matched without regard to case (-gib, -QUIET)" @('grow', '-Host', 'swimcoach', '-gib', '4', '-QUIET') @{
        Exit = 0; Stderr = ''; Calls = (& $growCalls -To 24) } -Setup { Set-Healthy -State 'stopped' }
      Test-Case "${s}: -Quiet prints no progress message on a stopped host, and still changes the volume" @('grow', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 0; Stderr = ''; Calls = (& $growCalls) } -Setup { Set-Healthy -State 'stopped' }
      Test-Case "${s}: a stopping host is not running, so it prints that it grows at next boot and starts no ssh" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1), $boot)); Calls = (& $growCalls); SshCalls = 0 } -Setup { Set-Healthy -State 'stopping' }
      Test-Case "${s}: a pending host is starting, so its volume is not changed and no ssh is started (D252 A8)" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: Host 'swimcoach' is starting, so no disk was changed; run the same command again once it runs.`n"
        Calls = @($cDescribeInstances, $cStack); SshCalls = 0 } -Setup { Set-Healthy -State 'pending' }

      # ---- A running host: the online grow ----
      $okStreams = { Set-Healthy; Set-Answer 'ssh' -Out $dfOut -Err $remoteErr -Code 0 }
      Test-Case "${s}: a running host prints Growing the filesystem online..., waits $growWaitSeconds seconds, starts one ssh, and passes its stdout and stderr through, exit 0" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stdout = $dfOut; Stderr = (Join-Lines @((& $growMsg1), $online, 'remote-step-stderr-line')); Calls = (& $growCalls); SshCalls = 1
        Check = {
          param($r, $t)
          # The wait is measured between two times the stand-ins logged: the start of the modify-volume
          # call and the start of the ssh. The operator waits after that call has returned, so a build
          # that waits 10 seconds leaves at least 10 seconds between them.
          $times = @(Get-Content -LiteralPath (Join-Path $standins 'run\ssh-time.log') -ErrorAction SilentlyContinue | Where-Object { $_.Trim() -ne '' })
          if ($times.Count -ne 1) { return 'The ssh did not record one start time' }
          $modify = @(Get-AwsCalls | Where-Object { $_.Args.Count -ge 2 -and $_.Args[0] -ceq 'ec2' -and $_.Args[1] -ceq 'modify-volume' })
          if ($modify.Count -ne 1) { return 'The modify-volume call did not record one start time' }
          $gap = ([DateTime]::new([long]$times[0], [DateTimeKind]::Utc) - [DateTime]::new($modify[0].Ticks, [DateTimeKind]::Utc)).TotalSeconds
          if ($gap -lt ($growWaitSeconds - 0.1)) { 'The ssh started less than 10 seconds after the modify-volume call' }
        } } -Setup $okStreams
      Test-Case "${s}: the ssh is ssh -o ClearAllForwardings=yes agentspace-host.swimcoach <remote command>, the host's own alias, the command one last argument" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stdout = $dfOut; Calls = (& $growCalls); SshCalls = 1
        Check = {
          param($r, $t)
          $a = @(ConvertFrom-Json -InputObject (@(Get-SshCalls))[0])
          if ($a.Count -ne 4) { return "The ssh got $($a.Count) arguments, not 4" }
          if ($a[0] -cne '-o' -or $a[1] -cne 'ClearAllForwardings=yes' -or $a[2] -cne 'agentspace-host.swimcoach') { return 'The first three ssh arguments are not -o ClearAllForwardings=yes agentspace-host.swimcoach' }
          if ([string]::IsNullOrWhiteSpace($a[3])) { return 'The remote command is empty' }
          if ($a[3] -match '[%"\x00-\x1f\x7f]') { return 'The remote command holds a percent sign, a double quote or a control character (gap FA-15)' }
          if ($a[3].EndsWith('\')) { return 'The remote command ends in a backslash (gap FA-15)' }
        } } -Setup $okStreams
      Test-Case "${s}: a running host makes no call to start the host, and no scp" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stdout = $dfOut; Calls = (& $growCalls); SshCalls = 1 } -Setup $okStreams
      Test-Case "${s}: -GiB 4 on a running host asks EC2 for the size plus 4 and prints it in both messages" @('grow', '-Host', 'swimcoach', '-GiB', '4') @{
        Exit = 0; Stdout = $dfOut; Stderr = (Join-Lines @((& $growMsg1 -To 24), $online, 'remote-step-stderr-line')); Calls = (& $growCalls -To 24); SshCalls = 1 } -Setup $okStreams
      Test-Case "${s}: -Quiet prints no progress message, and still passes the ssh's output through" @('grow', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 0; Stdout = $dfOut; Stderr = 'remote-step-stderr-line' + "`n"; Calls = (& $growCalls); SshCalls = 1 } -Setup $okStreams

      # ---- D36: a failed online grow ----
      foreach ($code in 1, 255) {
        $sshCode = $code
        Test-Case "${s}: an ssh that exits $code fails grow with the online-grow message, exit 1, and the volume's change stands (D36)" @('grow', '-Host', 'swimcoach') @{
          Exit = 1; Stdout = $dfOut; Stderr = (Join-Lines @((& $growMsg1), $online, 'remote-step-stderr-line', (& $failedOnline))); Calls = (& $growCalls); SshCalls = 1 } -Setup {
          Set-Healthy
          Set-Answer 'ssh' -Out $dfOut -Err $remoteErr -Code $sshCode
        }
      }
      Test-Case "${s}: a failed online grow with -GiB 3 names the new size, 23 GiB, in its message" @('grow', '-Host', 'swimcoach', '-GiB', '3') @{
        Exit = 1; Stderr = (Join-Lines @((& $growMsg1 -To 23), $online, (& $failedOnline -To 23))); Calls = (& $growCalls -To 23); SshCalls = 1 } -Setup {
        Set-Healthy
        Set-Answer 'ssh' -Code 255
      }
      Test-Case "${s}: -Quiet still prints the failed online grow, and nothing before it" @('grow', '-Host', 'swimcoach', '-Quiet') @{
        Exit = 1; Stderr = (Join-Lines @((& $failedOnline))); Calls = (& $growCalls); SshCalls = 1 } -Setup {
        Set-Healthy
        Set-Answer 'ssh' -Code 1
      }

      # ---- A refused volume change, and the AWS failures ----
      Test-Case "${s}: a refused volume change (a fifth change within 24 hours) fails with the CLI's error after the first message, and starts no ssh" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (Join-Lines @((& $growMsg1), 'agentspace: An error occurred (VolumeModificationRateExceeded) when calling the ModifyVolume operation: You''ve reached the maximum modification rate per volume limit.')); Calls = (& $growCalls); SshCalls = 0 } -Setup {
        Set-Healthy
        Set-Answer 'ec2-modify-volume' -Err 'An error occurred (VolumeModificationRateExceeded) when calling the ModifyVolume operation: You''ve reached the maximum modification rate per volume limit.' -Code 254
      }
      Test-Case "${s}: a volume change that AWS refuses since its last one is not done fails with a line of its own, and starts no ssh (D217 K6)" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (Join-Lines @((& $growMsg1), "agentspace: AWS is still making its last change of $vol, which can take hours, so nothing was grown; run the same command again once it is done.")); Calls = (& $growCalls); SshCalls = 0 } -Setup {
        Set-Healthy
        Set-Answer 'ec2-modify-volume' -Err 'An error occurred (IncorrectModificationState) when calling the ModifyVolume operation: The volume is currently in the OPTIMIZING state.' -Code 254
      }
      Test-Case "${s}: -GiB 0 is refused by grow as less than 1 (D61), with no AWS call and no ssh" @('grow', '-Host', 'swimcoach', '-GiB', '0') @{
        Exit = 1; Stderr = "agentspace: -GiB MUST be 1 or more for grow, not '0'.`n"; Calls = @(); SshCalls = 0 }
      Test-Case "${s}: the answer of ec2 modify-volume is not read beyond its exit code" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1), $boot)); Calls = (& $growCalls) } -Setup {
        Set-Healthy -State 'stopped'
        Set-Answer 'ec2-modify-volume' -Out 'not json at all'
      }
      Test-Case "${s}: a sign-in failure of the first call prints exactly the sign-in message, nothing else, exit 1" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "$signIn`n"; Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Err $signInTexts['aws login'] -Code 255
      }
      Test-Case "${s}: a sign-in failure of modify-volume prints the first message, then exactly the sign-in message" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (Join-Lines @((& $growMsg1), $signIn)); Calls = (& $growCalls) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-modify-volume' -Err $signInTexts['expired'] -Code 255
      }
      Test-Case "${s}: a failed describe-volumes prints no message and changes nothing" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = "agentspace: $otherAwsText`n"; Calls = @($cDescribeInstances, $cStack, $cDescribeVolumes) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Err $otherAwsText -Code 254
      }
      Test-Case "${s}: a describe-volumes answer with no Volumes[0].Size fails with Unexpected answer, and changes nothing" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-volumes' 'no Volumes[0].Size'); Calls = @($cDescribeInstances, $cStack, $cDescribeVolumes) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Out '{"Volumes":[{}]}'
      }
      Test-Case "${s}: a describe-volumes answer that is not JSON fails with Unexpected answer: not JSON, and changes nothing" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-volumes' 'not JSON'); Calls = @($cDescribeInstances, $cStack, $cDescribeVolumes) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-volumes' -Out '<html>'
      }
      Test-Case "${s}: a describe-instances answer with no State.Name fails with Unexpected answer, and changes nothing" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-instances' "no $member.State.Name"); Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -Without 'State')
      }
      Test-Case "${s}: a describe-instances answer with no root volume fails with Unexpected answer, and changes nothing" @('grow', '-Host', 'swimcoach') @{
        Exit = 1; Stderr = (& $unexpected 'ec2 describe-instances' "no $member.BlockDeviceMappings[].Ebs.VolumeId"); Calls = @($cDescribeInstances) } -Setup {
        Set-Healthy
        Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -Without 'RootMapping')
      }
      Test-Case "${s}: an instance type that is missing does not fail it, since it does not read InstanceType (AWS side, FB-08)" @('grow', '-Host', 'swimcoach') @{
        Exit = 0; Stderr = (Join-Lines @((& $growMsg1), $boot)); Calls = (& $growCalls) } -Setup {
        Set-Healthy -State 'stopped'
        Set-Answer 'ec2-describe-instances' -Out (New-InstanceDoc -State 'stopped' -Without 'InstanceType', 'LaunchTime')
      }

      # ---- The refusals of grow's arguments: usage errors, before any AWS call (Command line) ----
      $c = 'operator.md#command-line'
      Test-Case "${c}: -GiB abc is refused with -GiB MUST be a whole number, not 'abc'., and no AWS call" @('grow', '-Host', 'swimcoach', '-GiB', 'abc') @{
        Exit = 1; Stderr = "agentspace: -GiB MUST be a whole number, not 'abc'.`n"; Calls = @() }
      Test-Case "${c}: -GiB 2147483648 is out of the 32-bit range, so it is refused as not a whole number, and no AWS call" @('grow', '-Host', 'swimcoach', '-GiB', '2147483648') @{
        Exit = 1; Stderr = "agentspace: -GiB MUST be a whole number, not '2147483648'.`n"; Calls = @() }
      Test-Case "${c}: -GiB with no value is refused with -GiB needs a value., and no AWS call" @('grow', '-Host', 'swimcoach', '-GiB') @{
        Exit = 1; Stderr = "agentspace: -GiB needs a value.`n"; Calls = @() }
      Test-Case "${c}: -GiB given twice is refused with -GiB is given more than once., and no AWS call" @('grow', '-Host', 'swimcoach', '-GiB', '1', '-GiB', '2') @{
        Exit = 1; Stderr = "agentspace: -GiB is given more than once.`n"; Calls = @() }
      Test-Case "${c}: -Alias is refused with -Alias applies to up alone., and no AWS call" @('grow', '-Host', 'swimcoach', '-Alias', 'x') @{
        Exit = 1; Stderr = "agentspace: -Alias applies to up alone.`n"; Calls = @() }
      Test-Case "${c}: a second positional argument is refused with Unexpected argument 'extra'., and no AWS call" @('grow', '-Host', 'swimcoach', 'extra') @{
        Exit = 1; Stderr = "agentspace: Unexpected argument 'extra'.`n"; Calls = @() }
    }
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-unmet-commands.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
