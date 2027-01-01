#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `aws-roles` command and of its switch `-Check` (docs/operator.md, "aws-roles",
# "Command line"; D215 S1, S3, U1 to U4; D216 P1, P5; docs/conformance.md, "E1.16-T01-S04's cases and plants"). Card
# #0604 (E1.16-T01-S04). The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default
# from conformance/defaults.ps1.
#
# What it does: it runs the operator in a throwaway home (the harness's) with a made-up AWS CLI settings file and a
# stand-in `aws` that answers each read from a file of its own and logs every call with its arguments. ssh, scp and curl
# are tripwires. It judges the exit code, stdout, stderr, the calls and what the settings file's folder holds afterwards.
# **Every ID is made up**: the accounts 000000000000 and 111122223333 and the user `someone`. No real settings file is
# read or written, and no real AWS call is made. **No reason quotes what the program printed**: it names the line of the
# spec's text that differs.
#
# The role documents the stand-in answers with are the repository's own infra/run-command-role-{policy,trust}.json and
# infra/stacks-role-{policy,trust}.json, read as the run starts and filled with the made-up account and user.
#
# Cases (the IDs are this file's own, in each result's name):
#   AR1        The command's help, byte for byte.
#   AR2 to AR4 The command line: -Check on another command, another parameter for aws-roles, -Check with -Remove.
#   AR5, AR6   Making and -Remove with no console change nothing and never start the AWS CLI.
#   AR7 to AR9 -Check with everything as agentspace makes it, with -Quiet, and for an IAM user with a path.
#   AR10 to AR18  Each way a role differs, and several at once.
#   AR19 to AR23  Each way a profile differs.
#   AR24       -Check with nothing there at all.
#   AR25 to AR27  The forms of a settings file that -Check reads.
#   AR28, AR29 The settings files that are refused.
#   AR30, AR31 Where the settings file is.
#   AR32 to AR35  An expired sign-in, a refused read, a caller that is no IAM user, an answer that is not whole.
#   AR37       The warning of the AWS CLI's history file, which is no difference.
#   AR38 to AR40  Making and -Remove whole with -Confirm, and what -Confirm refuses.
#   AR36       No output of any run above holds a made-up identifier or a value of the settings file.
#
# Not shown here: the console's question and its yes, since the harness gives a program pipes and no console; what mends
# a role or a profile that differs; and a call refused at each place in turn. The crate's tests show those. Nor that only one of stdin and stderr at a console is refused, since both are pipes here.
#
# This file runs on Windows alone: the harness ends a run elsewhere with its one SKIPPED line.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-aws-roles.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')
# This file reads the repository's infra files below, so the harness's check of whether it can run here comes first.
Assert-ConformanceCanRun

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#aws-roles'
$line = 'operator.md#command-line'

# ---- The made-up identifiers ---------------------------------------------------------------------------------------------
$ArAccount = '000000000000'
$ArOtherAccount = '111122223333'
$ArUser = 'someone'
$ArUserArn = "arn:aws:iam::${ArAccount}:user/$ArUser"
$ArMarker = 'AR-MARKER'
$Rc = 'agentspace-run-command'
$Sk = 'agentspace-stacks'
$ArRoles = @($Rc, $Sk)

# ---- The texts, from docs/operator.md ------------------------------------------------------------------------------------
$help = (@'
Usage: agentspace-operator aws-roles [-Check | [-Remove] [-Confirm agentspace-stacks]] [-Quiet]

Makes the two AWS roles agentspace works through, agentspace-run-command and
agentspace-stacks, and a profile of the same name for each in your AWS
settings file. Your IAM user alone may take them. It prints every change
first, and makes none before you type yes, or without -Confirm. Run it again
at any time: what is already right is left as it is.

  -Check   Change nothing, and say what differs. It needs no console.
  -Remove  Take the two profiles out of the settings file, and then delete the
           two roles. agentspace then calls AWS as your own sign-in.
  -Confirm agentspace-stacks
           Ask nothing, and need no console. A session MUST NOT give it
           without Terry's explicit word for these roles.
  -Quiet   Print no progress; the changes, the question, what -Check finds and
           failures still print.

Only the two profiles are changed in the settings file, and a copy of the file
as it was is kept beside it. With neither a console to type at nor -Confirm,
it changes nothing.

Exit codes: 0 success, or nothing to change; 1 failure, no yes, or -Check
found something that differs.
'@ -replace "`r`n", "`n") + "`n"
$noConsole = 'agentspace: aws-roles needs a yes typed at a console, and there is none here, or -Confirm agentspace-stacks. Nothing was changed. aws-roles -Check needs neither.'
$differs = 'agentspace: aws-roles would change what differs. Nothing was changed.'
$notUser = 'agentspace: aws-roles needs the sign-in of an IAM user, and this one is not one. Nothing was changed.'
$noFullPath = 'agentspace: AWS_CONFIG_FILE does not name a file by its full path, so the AWS settings file was not found. Nothing was changed.'
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$cannotChange = '\Aagentspace: The AWS settings file cannot be changed: [^\r\n]+\. Nothing was changed\.\n\z'
$notRead = '\Aagentspace: AWS could not be read: [^\r\n]+\. Nothing was changed\.\n\z'

# ---- Results -------------------------------------------------------------------------------------------------------------
$script:ArRuns = [System.Collections.Generic.List[object]]::new()
function New-ArProblems { , [System.Collections.Generic.List[string]]::new() }
function Write-ArResult([string]$Name, $Problems) {
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked (@($Problems) -join '; ')) }
}
# Runs a case's body and writes its one result. An error in the check is a FAIL of that case, and the file goes on.
function Invoke-ArCase([string]$Name, [scriptblock]$Body) {
  try {
    $p = New-ArProblems
    & $Body $p
    Write-ArResult $Name $p
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}

# ---- The files of the home -----------------------------------------------------------------------------------------------
function Write-ArBytes([string]$Path, [AllowEmptyCollection()][byte[]]$Bytes) {
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $Path), $Bytes)
}
function Write-ArText([string]$Path, [AllowEmptyString()][string]$Text) { Write-ArBytes $Path ([Text.UTF8Encoding]::new($false).GetBytes($Text)) }
function Remove-ArPath([string]$Path) {
  if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $Path) -Recurse -Force }
}
# Takes both folders a settings file is looked for in away, and writes the file that is given, where it is given.
function Set-ArSettings([AllowNull()]$Content, [string]$Path = $settings) {
  Remove-ArPath (Split-Path -Parent $settings)
  Remove-ArPath (Split-Path -Parent $dotAws)
  if ($null -eq $Content) { return }
  if ($Content -is [byte[]]) { Write-ArBytes $Path $Content } else { Write-ArText $Path ([string]$Content) }
}
# Both folders: whether each is there, the names in it and each file's bytes. A write, a copy, a new folder or a file
# that was left behind changes this text.
function Get-ArState {
  $rows = foreach ($dir in @((Split-Path -Parent $settings), (Split-Path -Parent $dotAws))) {
    $label = Split-Path -Leaf $dir
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { "$label is not there"; continue }
    "$label is there"
    foreach ($item in @(Get-ChildItem -LiteralPath $dir -Recurse -Force | Sort-Object -Property FullName)) {
      if ($item.PSIsContainer) { "$label folder $($item.Name)" }
      else { "$label file $($item.Name) " + [Convert]::ToBase64String([IO.File]::ReadAllBytes($item.FullName)) }
    }
  }
  @($rows) -join "`n"
}

# ---- A settings file -----------------------------------------------------------------------------------------------------
# The lines before agentspace's profiles: comments, the default profile and another, each with a marker that no output
# may hold.
$ArBefore = @(
  "# $ArMarker-comment", '[default]', 'region = us-east-2', "output = $ArMarker-default", '',
  '[profile other]', "aws_secret_access_key = $ArMarker-secret", ''
)
function Get-ArRoleArn([string]$Role, [string]$Account = $ArAccount) { "arn:aws:iam::${Account}:role/$Role" }
# One profile as agentspace makes it, with a blank line after it.
function Get-ArProfileLines([string]$Role, [AllowNull()][string]$RoleArn = (Get-ArRoleArn $Role), [AllowNull()][string]$Source = 'default') {
  $lines = @("[profile $Role]")
  if ($RoleArn) { $lines += "role_arn = $RoleArn" }
  if ($Source) { $lines += "source_profile = $Source" }
  $lines + ''
}
function Join-ArLines([string[]]$Lines, [string]$Eol = "`r`n") { ($Lines -join $Eol) + $Eol }
# The whole file: what comes before, then each profile's lines.
function Get-ArSettingsText([string[]]$RcLines = (Get-ArProfileLines $Rc), [string[]]$SkLines = (Get-ArProfileLines $Sk)) {
  Join-ArLines (@($ArBefore) + @($RcLines) + @($SkLines))
}

# ---- The documents, from infra -------------------------------------------------------------------------------------------
$ArRepo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
function Get-ArDocument([string]$Role, [string]$Kind, [string]$UserName = $ArUser) {
  $stem = if ($Role -ceq $Rc) { 'run-command-role' } else { 'stacks-role' }
  $text = [IO.File]::ReadAllText((Join-Path $ArRepo "infra\$stem-$Kind.json"))
  $text.Replace('<account-id>', $ArAccount).Replace('<user-name>', $UserName)
}
# A document with the members of every object in the reverse order, so that a comparison of texts finds a difference
# where a comparison as JSON finds none.
function ConvertTo-ArReversed($Value) {
  if ($Value -is [System.Collections.IDictionary]) {
    $o = [ordered]@{}
    $keys = @($Value.Keys)
    [array]::Reverse($keys)
    foreach ($k in $keys) { $o[$k] = ConvertTo-ArReversed $Value[$k] }
    return $o
  }
  if ($Value -is [array]) {
    $items = @(foreach ($x in $Value) { , (ConvertTo-ArReversed $x) })
    return , $items
  }
  $Value
}
function ConvertTo-ArCompact($Value) { ConvertTo-Json -InputObject $Value -Depth 20 -Compress }
function Get-ArOtherShape([string]$Text) { ConvertTo-ArCompact (ConvertTo-ArReversed (ConvertFrom-Json -InputObject $Text -AsHashtable -DateKind String)) }

# ---- The answers of the stand-in -----------------------------------------------------------------------------------------
function New-ArStep([string]$Out = '', [string]$Err = '', [int]$Code = 0) { @{ Out = $Out; Err = $Err; Code = $Code } }
function New-ArIdentity([string]$Arn = $ArUserArn, [string]$Account = $ArAccount) {
  New-ArStep (ConvertTo-ArCompact ([ordered]@{ UserId = 'AIDAEXAMPLE'; Account = $Account; Arn = $Arn }))
}
# The role document is put into the answer as its own text, never parsed and written again.
function New-ArRole([string]$Role, [string]$Trust, [string]$Path = '/', [int]$Seconds = 3600) {
  New-ArStep ('{"Role":{"Path":"' + $Path + '","RoleName":"' + $Role + '","RoleId":"AROAEXAMPLE","Arn":"arn:aws:iam::' + $ArAccount + ':role' + $Path + $Role + '","CreateDate":"2026-12-27T00:00:00+00:00","AssumeRolePolicyDocument":' + $Trust + ',"MaxSessionDuration":' + $Seconds + '}}')
}
function New-ArNoRole([string]$Role) { New-ArStep '' "An error occurred (NoSuchEntity) when calling the GetRole operation: The role with name $Role cannot be found." 254 }
function New-ArNames([string[]]$Names) { New-ArStep (ConvertTo-ArCompact ([ordered]@{ PolicyNames = @($Names) })) }
function New-ArPolicy([string]$Role, [string]$Document) { New-ArStep ('{"RoleName":"' + $Role + '","PolicyName":"' + $Role + '","PolicyDocument":' + $Document + '}') }
function New-ArAttached([string[]]$Names = @()) {
  $list = @($Names | ForEach-Object { [ordered]@{ PolicyName = $_; PolicyArn = "arn:aws:iam::aws:policy/$_" } })
  New-ArStep (ConvertTo-ArCompact ([ordered]@{ AttachedPolicies = $list }))
}
# Everything as agentspace makes it, keyed by `<service> <operation>` and, for IAM, the role's name.
function New-ArAnswers([string]$UserName = $ArUser) {
  $a = @{}
  $a['sts get-caller-identity'] = New-ArIdentity -Arn "arn:aws:iam::${ArAccount}:user/$UserName"
  foreach ($r in $ArRoles) {
    $a["iam get-role $r"] = New-ArRole $r (Get-ArOtherShape (Get-ArDocument $r 'trust' $UserName))
    $a["iam list-role-policies $r"] = New-ArNames @($r)
    $a["iam get-role-policy $r"] = New-ArPolicy $r (Get-ArOtherShape (Get-ArDocument $r 'policy' $UserName))
    $a["iam list-attached-role-policies $r"] = New-ArAttached
  }
  $a
}

# ---- The calls -----------------------------------------------------------------------------------------------------------
$ArIdentityCall = 'sts get-caller-identity --region us-east-2 --output json'
# The reads of one role, in their order.
function Get-ArRoleCalls([string]$Role, [switch]$NotThere, [switch]$NoPolicy) {
  "iam get-role --region us-east-2 --output json --role-name $Role"
  if ($NotThere) { return }
  "iam list-role-policies --region us-east-2 --output json --role-name $Role"
  if (-not $NoPolicy) { "iam get-role-policy --region us-east-2 --output json --role-name $Role --policy-name $Role" }
  "iam list-attached-role-policies --region us-east-2 --output json --role-name $Role"
}
function Get-ArCalls { @($ArIdentityCall) + @(Get-ArRoleCalls $Rc) + @(Get-ArRoleCalls $Sk) }
# The calls with one role's replaced.
function Get-ArCallsWith([string]$Role, [switch]$NotThere, [switch]$NoPolicy) {
  $mine = @(Get-ArRoleCalls $Role -NotThere:$NotThere -NoPolicy:$NoPolicy)
  if ($Role -ceq $Rc) { @($ArIdentityCall) + $mine + @(Get-ArRoleCalls $Sk) } else { @($ArIdentityCall) + @(Get-ArRoleCalls $Rc) + $mine }
}

# ---- One run -------------------------------------------------------------------------------------------------------------
# Runs the operator once: the answers are written for the stand-in, the logs of the run before are removed, and what
# the run did comes back with it. The settings file is the case's to write, before the run.
function Invoke-ArRun {
  param([Parameter(Mandatory)][string[]]$Arguments, [hashtable]$Answers = @{}, [string]$InputText = '', [hashtable]$Extra = @{})
  Remove-ArPath $answerDir
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $answerDir) | Out-Null
  foreach ($key in $Answers.Keys) {
    $stem = Join-Path $answerDir ($key -replace ' ', '-')
    Write-ArText "$stem.code" "$($Answers[$key].Code)`r`n"
    if ($Answers[$key].Out) { Write-ArText "$stem.out" $Answers[$key].Out }
    if ($Answers[$key].Err) { Write-ArText "$stem.err" ($Answers[$key].Err + "`n") }
  }
  foreach ($f in @($callLog) + $startLogs) { Remove-ArPath $f }
  $e = @{}
  foreach ($k in $trip.Keys) { $e[$k] = $trip[$k] }
  $e['AGENTSPACE_AWS_CMD'] = $aws
  foreach ($k in $Extra.Keys) { $e[$k] = $Extra[$k] }
  $run = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments $Arguments -InputJson $InputText -Environment $e -TimeoutSeconds 90
  $calls = @()
  if (Test-Path -LiteralPath $callLog -PathType Leaf) {
    $calls = @(Read-ConformanceLines $callLog | Where-Object { $_ -ne '' } | ForEach-Object { ($_ -creplace '(?<=\A| )"([^" ]+)"(?= |\z)', '$1').TrimEnd() })
  }
  $run | Add-Member -NotePropertyName Calls -NotePropertyValue $calls
  $run | Add-Member -NotePropertyName AwsStarts -NotePropertyValue (Get-StandInCallCount -Log $startLogs[0])
  $run | Add-Member -NotePropertyName OtherStarts -NotePropertyValue ([int]((@($startLogs | Select-Object -Skip 1) | ForEach-Object { Get-StandInCallCount -Log $_ } | Measure-Object -Sum).Sum))
  $script:ArRuns.Add($run)
  $run
}

# ---- Judging a run -------------------------------------------------------------------------------------------------------
# A reason names the line of the spec's text that differs, and never quotes the program's output.
function Add-ArText($Problems, [string]$Label, [string]$What, [string]$Got, [string]$Want) {
  if ($Got -ceq $Want) { return }
  if ($Got.Contains("`r")) { $Problems.Add("${Label}: $What holds a carriage return"); return }
  $g = $Got -split "`n"
  $w = $Want -split "`n"
  for ($i = 0; $i -lt [Math]::Max($g.Count, $w.Count); $i++) {
    $a = if ($i -lt $g.Count) { $g[$i] } else { $null }
    $b = if ($i -lt $w.Count) { $w[$i] } else { $null }
    if ($a -cne $b) {
      if ($null -eq $b) { $Problems.Add("${Label}: $What has more lines than the expected $($w.Count - 1)") }
      elseif ($null -eq $a) { $Problems.Add("${Label}: $What stops before line $($i + 1), '$b'") }
      else { $Problems.Add("${Label}: $What line $($i + 1) is not '$b'") }
      return
    }
  }
  $Problems.Add("${Label}: $What differs")
}
# The exit code, both streams, and that no ssh, scp or curl was started.
function Add-ArRun($Problems, [string]$Label, $Run, [int]$Exit, [string]$Stdout, [string]$Stderr) {
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out") }
  elseif ($Run.ExitCode -ne $Exit) { $Problems.Add("${Label}: exit $($Run.ExitCode), not $Exit") }
  Add-ArText $Problems $Label 'stdout' $Run.Stdout $Stdout
  Add-ArText $Problems $Label 'stderr' $Run.Stderr $Stderr
  if ($Run.OtherStarts -gt 0) { $Problems.Add("${Label}: ssh, scp or curl was started") }
}
# A run whose stderr is one line of a form the spec gives, its reason being the program's own.
function Add-ArForm($Problems, [string]$Label, $Run, [string]$Pattern) {
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out") }
  elseif ($Run.ExitCode -ne 1) { $Problems.Add("${Label}: exit $($Run.ExitCode), not 1") }
  Add-ArText $Problems $Label 'stdout' $Run.Stdout ''
  if ($Run.Stderr -cnotmatch $Pattern) { $Problems.Add("${Label}: stderr is not the one line of the spec's form") }
  if ($Run.OtherStarts -gt 0) { $Problems.Add("${Label}: ssh, scp or curl was started") }
}
function Add-ArNeverStarted($Problems, [string]$Label, $Run) {
  if ($Run.AwsStarts -gt 0 -or $Run.Calls.Count -gt 0) { $Problems.Add("${Label}: the AWS CLI was started") }
}
# The calls, whole and in order.
function Add-ArCalls($Problems, [string]$Label, $Run, [string[]]$Want) {
  $got = @($Run.Calls)
  for ($i = 0; $i -lt [Math]::Max($got.Count, $Want.Count); $i++) {
    if ($i -ge $Want.Count) { $Problems.Add("${Label}: $($got.Count) AWS calls, not $($Want.Count)"); return }
    if ($i -ge $got.Count) { $Problems.Add("${Label}: $($got.Count) AWS calls, not $($Want.Count); the first missing is '$($Want[$i])'"); return }
    if ($got[$i] -cne $Want[$i]) { $Problems.Add("${Label}: AWS call $($i + 1) is not '$($Want[$i])'"); return }
  }
}
function Add-ArUnchanged($Problems, [string]$Label, [string]$Before) {
  if ((Get-ArState) -cne $Before) { $Problems.Add("${Label}: the settings file or its folder changed") }
}
# What -Check prints: four lines, and the fifth when something differs. An empty text is "as agentspace makes it".
function Get-ArFindings([string]$RcRole = '', [string]$SkRole = '', [string]$RcProfile = '', [string]$SkProfile = '') {
  $text = ''
  foreach ($row in @(@('role', $Rc, $RcRole), @('role', $Sk, $SkRole), @('profile', $Rc, $RcProfile), @('profile', $Sk, $SkProfile))) {
    $text += if ($row[2]) { "The $($row[0]) $($row[1]) differs: $($row[2]).`n" } else { "The $($row[0]) $($row[1]) is as agentspace makes it.`n" }
  }
  if ($RcRole -or $SkRole -or $RcProfile -or $SkProfile) { $text += "$differs`n" }
  $text
}
# One whole -Check: the settings file as it stands, the answers, the findings and the calls.
function Add-ArCheck {
  param($Problems, [string]$Label, [hashtable]$Answers, [string]$Want, [string[]]$Calls = (Get-ArCalls), [string[]]$More = @(), [hashtable]$Extra = @{})
  $before = Get-ArState
  $run = Invoke-ArRun -Arguments (@('aws-roles', '-Check') + $More) -Answers $Answers -Extra $Extra
  $exit = if ($Want.EndsWith("$differs`n")) { 1 } else { 0 }
  Add-ArRun $Problems $Label $run $exit '' $Want
  Add-ArCalls $Problems $Label $run $Calls
  Add-ArUnchanged $Problems $Label $before
}
# A role's findings as the parameters of Get-ArFindings.
function Get-ArRoleFindings([string]$Role, [string]$What) { if ($Role -ceq $Rc) { Get-ArFindings -RcRole $What } else { Get-ArFindings -SkRole $What } }
function Get-ArProfileFindings([string]$Role, [string]$What) { if ($Role -ceq $Rc) { Get-ArFindings -RcProfile $What } else { Get-ArFindings -SkProfile $What } }
# A settings file with one of the two profiles replaced.
function Get-ArSettingsWith([string]$Role, [string[]]$Lines) {
  if ($Role -ceq $Rc) { Get-ArSettingsText -RcLines $Lines } else { Get-ArSettingsText -SkLines $Lines }
}
function Get-ArOtherRole([string]$Role) { if ($Role -ceq $Rc) { $Sk } else { $Rc } }

$h = New-ConformanceHome
try {
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  # The gate comes before any settings file is written in the home.
  $gate = Test-AwsUnreachable -ConformanceHome $h
  if (-not $gate.Unreachable) {
    Write-ConformanceResult -Name "${sec}: the aws-roles command" -Status SKIPPED -Reason $gate.Reason
  } elseif (-not $program) {
    Write-ConformanceResult -Name "${sec}: the aws-roles command" -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'
  } else {
    $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
    $standins = Join-Path $h.Root 'standins'
    $answerDir = Join-Path $standins 'answers'
    $callLog = Join-Path $standins 'aws-full-calls.txt'
    $startLogs = @('aws-roles-calls.log', 'ssh-tripwire-calls.log', 'scp-tripwire-calls.log', 'curl-tripwire-calls.log' | ForEach-Object { Join-Path $standins $_ })
    # The stand-in: it logs the whole call, and answers it from the files that are named by its first two arguments and,
    # for a call with --role-name, by that name too. A call with no answer fails with exit 97.
    $aws = New-OperatorStandIn -ConformanceHome $h -Name 'aws-roles' -Body @(
      '>>"%~dp0aws-full-calls.txt" echo(%*',
      'set "ArKey=%~1-%~2"',
      'if "%~7"=="--role-name" set "ArKey=%~1-%~2-%~8"',
      'if not exist "%~dp0answers\%ArKey%.code" goto none',
      'if exist "%~dp0answers\%ArKey%.out" type "%~dp0answers\%ArKey%.out"',
      'if exist "%~dp0answers\%ArKey%.err" type "%~dp0answers\%ArKey%.err" 1>&2',
      'set /p ArCode=<"%~dp0answers\%ArKey%.code"',
      'exit /b %ArCode%',
      ':none',
      'echo The stand-in has no answer for this call. 1>&2',
      'exit /b 97'
    )
    $settings = Join-Path $h.UserProfile 'no-aws\config'
    $dotAws = Join-Path $h.UserProfile '.aws\config'

    # ================ The command line ================
    Invoke-ArCase "${sec}: AR1 the help is the spec's, byte for byte, on stdout with exit 0, by -h and --help in any case and with other parameters before it, -Check before the command among them, and nothing is started (plant ar1-check-takes-value)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      $before = Get-ArState
      foreach ($a in @(
          @('aws-roles', '-h'), @('aws-roles', '--help'), @('AWS-ROLES', '-H'), @('aws-roles', '-Check', '-h'), @('-Check', 'aws-roles', '-h'),
          @('-Remove', 'aws-roles', '--HELP'), @('aws-roles', '-Quiet', '--help'), @('aws-roles', '-Host', 'x', '--help'), @('aws-roles', '-Check', '-Remove', '-h')
        )) {
        $label = $a -join ' '
        $run = Invoke-ArRun -Arguments $a
        Add-ArRun $p $label $run 0 $help ''
        Add-ArNeverStarted $p $label $run
      }
      Add-ArUnchanged $p 'After them all' $before
    }

    Invoke-ArCase "${line}: AR2 -Check is refused by name for each of the nineteen other commands, before or after the command, with exit 1 and nothing started (plant ar2-check-not-refused)" {
      param($p)
      $others = 'deploy', 'up', 'sync', 'bootstrap', 'provision', 'ca', 'down', 'status', 'grow', 'guard', 'retire', 'github-token', 'region', 'network', 'shared', 'disk', 'boot-disk', 'desktop', 'tailscale-client'
      $rows = @(foreach ($c in $others) { , @($c, @($c, '-Check')) }) + @(, @('status', @('-Check', 'status'))) + @(, @('down', @('down', '-cHeCk', '-Host', 'agentspace')))
      foreach ($row in $rows) {
        $label = $row[1] -join ' '
        $run = Invoke-ArRun -Arguments $row[1]
        Add-ArRun $p $label $run 1 '' "agentspace: -Check does not apply to $($row[0]).`n"
        Add-ArNeverStarted $p $label $run
      }
    }

    Invoke-ArCase "${line}: AR3 every parameter but -Check, -Remove, -Confirm and -Quiet is refused for aws-roles by name, alone and beside -Check and -Remove, with exit 1 and nothing started (plant ar3-host-taken)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      $before = Get-ArState
      $others = @(
        @('-Host', 'agentspace'), @('-Platform', 'linux/amd64'), @('-All'), @('-GiB', '4'), @('-Alias', 'x'), @('-InstanceType', 'm8a.large'),
        @('-Unleased'), @('-Project', 'agentspace'), @('-Set', 'us-east-1'), @('-Region', 'us-east-1'), @('-Add', 'D'),
        @('-Grow', 'D'), @('-DiscardWork'), @('-Join'), @('-PutAway'), @('-BringBack'), @('-DryRun')
      )
      foreach ($extra in $others) {
        foreach ($base in @(@('aws-roles'), @('aws-roles', '-Check'), @('aws-roles', '-Remove'))) {
          $a = @($base) + @($extra)
          $label = $a -join ' '
          $run = Invoke-ArRun -Arguments $a
          Add-ArRun $p $label $run 1 '' "agentspace: $($extra[0]) does not apply to aws-roles.`n"
          Add-ArNeverStarted $p $label $run
        }
      }
      Add-ArUnchanged $p 'After them all' $before
    }

    Invoke-ArCase "${line}: AR4 -Check with -Remove is refused in either order, -Check given twice is refused, and -Remove takes no letter, each with exit 1 and nothing started (plant ar4-check-and-remove-taken)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      $before = Get-ArState
      $both = 'agentspace: -Check and -Remove cannot be given together.'
      foreach ($row in @(
          @($both, @('aws-roles', '-Check', '-Remove')), @($both, @('aws-roles', '-Remove', '-Check')), @($both, @('-Remove', '-Quiet', '-Check', 'aws-roles')),
          @('agentspace: -Check is given more than once.', @('aws-roles', '-Check', '-check')),
          @('agentspace: Unexpected argument ''D''.', @('aws-roles', '-Remove', 'D'))
        )) {
        $label = $row[1] -join ' '
        $run = Invoke-ArRun -Arguments $row[1]
        Add-ArRun $p $label $run 1 '' "$($row[0])`n"
        Add-ArNeverStarted $p $label $run
      }
      Add-ArUnchanged $p 'After them all' $before
    }

    # ================ No console ================
    Invoke-ArCase "${sec}: AR5 making, with and without -Quiet, with stdin closed or with yes piped to it, with a settings file or none, exits 1 with the one line, never starts the AWS CLI and changes nothing (plants ar5-no-console-check, ar6-console-check-after-reads)" {
      param($p)
      $answers = New-ArAnswers
      foreach ($r in $ArRoles) { $answers["iam get-role $r"] = New-ArNoRole $r }
      foreach ($file in @(@('a settings file', (Join-ArLines $ArBefore)), @('no settings file', $null))) {
        foreach ($typed in @(@('stdin closed', ''), @('yes piped', "yes`n"))) {
          foreach ($a in @(@('aws-roles'), @('aws-roles', '-Quiet'))) {
            $label = "$($a -join ' '), $($typed[0]), $($file[0])"
            Set-ArSettings $file[1]
            $before = Get-ArState
            $run = Invoke-ArRun -Arguments $a -Answers $answers -InputText $typed[1]
            Add-ArRun $p $label $run 1 '' "$noConsole`n"
            Add-ArNeverStarted $p $label $run
            Add-ArUnchanged $p $label $before
          }
        }
      }
    }

    Invoke-ArCase "${sec}: AR6 -Remove, with and without -Quiet, with stdin closed or with yes piped to it, with the profiles there or no settings file, exits 1 with the one line, never starts the AWS CLI and changes nothing (plants ar5-no-console-check, ar7-remove-not-guarded)" {
      param($p)
      $answers = New-ArAnswers
      foreach ($file in @(@('the profiles there', (Get-ArSettingsText)), @('no settings file', $null))) {
        foreach ($typed in @(@('stdin closed', ''), @('yes piped', "yes`n"))) {
          foreach ($a in @(@('aws-roles', '-Remove'), @('aws-roles', '-Remove', '-Quiet'))) {
            $label = "$($a -join ' '), $($typed[0]), $($file[0])"
            Set-ArSettings $file[1]
            $before = Get-ArState
            $run = Invoke-ArRun -Arguments $a -Answers $answers -InputText $typed[1]
            Add-ArRun $p $label $run 1 '' "$noConsole`n"
            Add-ArNeverStarted $p $label $run
            Add-ArUnchanged $p $label $before
          }
        }
      }
    }

    # ================ -Check: everything as made ================
    Invoke-ArCase "${sec}: AR7 -Check with both roles and both profiles as agentspace makes them exits 0 with the four lines, makes the nine reads and no other call, as the plain sign-in, and changes nothing, however the answers order and space their documents (plants ar8-stacks-given-run-command-documents, ar9-stacks-read-first)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      Add-ArCheck -Problems $p -Label 'Documents in another order' -Answers (New-ArAnswers) -Want (Get-ArFindings)
      $answers = New-ArAnswers
      foreach ($r in $ArRoles) {
        $answers["iam get-role $r"] = New-ArRole $r (Get-ArDocument $r 'trust')
        $answers["iam get-role-policy $r"] = New-ArPolicy $r (Get-ArDocument $r 'policy')
      }
      Add-ArCheck -Problems $p -Label 'Documents as infra writes them' -Answers $answers -Want (Get-ArFindings)
      foreach ($r in $ArRoles) {
        foreach ($kind in 'trust', 'policy') {
          if ((Get-ArDocument $r $kind) -cmatch '<[a-z-]+>') { $p.Add("The $kind document of $r holds a placeholder that the check does not fill") }
        }
      }
    }

    Invoke-ArCase "${sec}: AR8 -Check -Quiet prints the same four lines and exits 0, and with something that differs the same five lines and exits 1 (plant ar10-quiet-silences-check)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      Add-ArCheck -Problems $p -Label 'Nothing differs' -Answers (New-ArAnswers) -Want (Get-ArFindings) -More @('-Quiet')
      $answers = New-ArAnswers
      $answers["iam get-role $Sk"] = New-ArNoRole $Sk
      Add-ArCheck -Problems $p -Label 'A role is not there' -Answers $answers -Want (Get-ArRoleFindings $Sk 'it is not there') -Calls (Get-ArCallsWith $Sk -NotThere) -More @('-Quiet')
    }

    Invoke-ArCase "${sec}: AR9 an IAM user with a path is named by all that follows user/ in the trust, and -Check exits 0 (plant ar11-user-name-last-part)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      Add-ArCheck -Problems $p -Label 'A user with a path' -Answers (New-ArAnswers -UserName "team/$ArUser") -Want (Get-ArFindings)
    }

    # ================ -Check: how a role differs ================
    Invoke-ArCase "${sec}: AR10 a role that AWS says is not there is 'it is not there', and nothing more is asked of it (plant ar12-missing-role-is-a-failed-read)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $answers["iam get-role $r"] = New-ArNoRole $r
        Add-ArCheck -Problems $p -Label $r -Answers $answers -Want (Get-ArRoleFindings $r 'it is not there') -Calls (Get-ArCallsWith $r -NotThere)
      }
    }

    Invoke-ArCase "${sec}: AR11 a role at another path than / is 'it is at another path' (plant ar13-path-not-compared)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $answers["iam get-role $r"] = New-ArRole $r (Get-ArDocument $r 'trust') -Path '/team/'
        Add-ArCheck -Problems $p -Label $r -Answers $answers -Want (Get-ArRoleFindings $r 'it is at another path')
      }
    }

    Invoke-ArCase "${sec}: AR12 a trust that names another user, the account's root, or one principal more than the built-in one is 'another may take it' (plant ar14-trust-not-compared)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        foreach ($other in @(
            @('another user', "arn:aws:iam::${ArAccount}:user/other"),
            @('the account''s root', "arn:aws:iam::${ArAccount}:root"),
            @('a user of another account', "arn:aws:iam::${ArOtherAccount}:user/$ArUser")
          )) {
          $trust = (Get-ArDocument $r 'trust').Replace($ArUserArn, $other[1])
          if ($trust -ceq (Get-ArDocument $r 'trust')) { $p.Add("${r}: the built-in trust does not name the user, so this case changes nothing") }
          $answers = New-ArAnswers
          $answers["iam get-role $r"] = New-ArRole $r $trust
          Add-ArCheck -Problems $p -Label "$r, $($other[0])" -Answers $answers -Want (Get-ArRoleFindings $r 'another may take it')
        }
        $doc = ConvertFrom-Json -InputObject (Get-ArDocument $r 'trust') -AsHashtable -DateKind String
        $doc['Statement'] = @($doc['Statement']) + @(@{ Effect = 'Allow'; Principal = @{ AWS = '*' }; Action = 'sts:AssumeRole' })
        $answers = New-ArAnswers
        $answers["iam get-role $r"] = New-ArRole $r (ConvertTo-ArCompact $doc)
        Add-ArCheck -Problems $p -Label "$r, a statement more" -Answers $answers -Want (Get-ArRoleFindings $r 'another may take it')
      }
    }

    Invoke-ArCase "${sec}: AR13 a role whose session lasts another time than 3600 seconds is 'a session lasts another time than an hour' (plant ar15-duration-not-compared)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $answers["iam get-role $r"] = New-ArRole $r (Get-ArDocument $r 'trust') -Seconds 43200
        Add-ArCheck -Problems $p -Label $r -Answers $answers -Want (Get-ArRoleFindings $r 'a session lasts another time than an hour')
      }
    }

    Invoke-ArCase "${sec}: AR14 a role with no inline policy of its own name is 'its policy is not there', and no policy is asked for (plant ar16-missing-policy-passes)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $answers["iam list-role-policies $r"] = New-ArNames @()
        Add-ArCheck -Problems $p -Label $r -Answers $answers -Want (Get-ArRoleFindings $r 'its policy is not there') -Calls (Get-ArCallsWith $r -NoPolicy)
      }
    }

    Invoke-ArCase "${sec}: AR15 a role whose policy is not the built-in one, filled, is 'its policy is another' (plant ar17-policy-not-compared)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $doc = ConvertFrom-Json -InputObject (Get-ArDocument $r 'policy') -AsHashtable -DateKind String
        $doc['Statement'] = @($doc['Statement']) + @(@{ Effect = 'Allow'; Action = '*'; Resource = '*' })
        $answers = New-ArAnswers
        $answers["iam get-role-policy $r"] = New-ArPolicy $r (ConvertTo-ArCompact $doc)
        Add-ArCheck -Problems $p -Label "$r, a statement more" -Answers $answers -Want (Get-ArRoleFindings $r 'its policy is another')
        $answers = New-ArAnswers
        $answers["iam get-role-policy $r"] = New-ArPolicy $r (Get-ArDocument (Get-ArOtherRole $r) 'policy')
        Add-ArCheck -Problems $p -Label "$r, the other role's policy" -Answers $answers -Want (Get-ArRoleFindings $r 'its policy is another')
      }
    }

    Invoke-ArCase "${sec}: AR16 a role with one inline policy more is 'it has 1 other policy' (plant ar18-other-inline-not-counted)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $answers["iam list-role-policies $r"] = New-ArNames @($r, 'extra')
        Add-ArCheck -Problems $p -Label $r -Answers $answers -Want (Get-ArRoleFindings $r 'it has 1 other policy')
      }
    }

    Invoke-ArCase "${sec}: AR17 an attached policy is another policy: one is 'it has 1 other policy', and two beside one inline are 'it has 3 other policies' (plant ar19-attached-not-counted)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $answers["iam list-attached-role-policies $r"] = New-ArAttached @('AdministratorAccess')
        Add-ArCheck -Problems $p -Label "$r, one attached" -Answers $answers -Want (Get-ArRoleFindings $r 'it has 1 other policy')
        $answers = New-ArAnswers
        $answers["iam list-role-policies $r"] = New-ArNames @('extra', $r)
        $answers["iam list-attached-role-policies $r"] = New-ArAttached @('AdministratorAccess', 'ReadOnlyAccess')
        Add-ArCheck -Problems $p -Label "$r, one inline and two attached" -Answers $answers -Want (Get-ArRoleFindings $r 'it has 3 other policies')
      }
    }

    Invoke-ArCase "${sec}: AR18 everything that differs in a role is named on its one line, in the spec's order (plant ar20-what-order)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($r in $ArRoles) {
        $answers = New-ArAnswers
        $trust = (Get-ArDocument $r 'trust').Replace($ArUserArn, "arn:aws:iam::${ArAccount}:user/other")
        $answers["iam get-role $r"] = New-ArRole $r $trust -Path '/team/' -Seconds 7200
        $answers["iam get-role-policy $r"] = New-ArPolicy $r (Get-ArDocument (Get-ArOtherRole $r) 'policy')
        $answers["iam list-attached-role-policies $r"] = New-ArAttached @('ReadOnlyAccess')
        Add-ArCheck -Problems $p -Label "$r, five things" -Answers $answers -Want (Get-ArRoleFindings $r 'it is at another path, another may take it, a session lasts another time than an hour, its policy is another, it has 1 other policy')
        $answers = New-ArAnswers
        $answers["iam get-role $r"] = New-ArRole $r (Get-ArDocument $r 'trust') -Seconds 7200
        $answers["iam list-role-policies $r"] = New-ArNames @('extra')
        Add-ArCheck -Problems $p -Label "$r, a policy under another name" -Answers $answers -Want (Get-ArRoleFindings $r 'a session lasts another time than an hour, its policy is not there, it has 1 other policy') -Calls (Get-ArCallsWith $r -NoPolicy)
      }
    }

    # ================ -Check: how a profile differs ================
    Invoke-ArCase "${sec}: AR19 a profile that is not in the file is 'it is not there', and a header whose name only starts with a role's, or that lacks the word profile, is not it (plant ar21-header-matched-by-prefix)" {
      param($p)
      foreach ($r in $ArRoles) {
        Set-ArSettings (Get-ArSettingsWith $r @())
        Add-ArCheck -Problems $p -Label $r -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'it is not there')
        foreach ($header in @("[profile $r-old]", "[$r]", "[profile x$r]")) {
          Set-ArSettings (Get-ArSettingsWith $r @($header, "role_arn = $(Get-ArRoleArn $r)", 'source_profile = default', ''))
          Add-ArCheck -Problems $p -Label "$r, with $header" -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'it is not there')
        }
      }
    }

    Invoke-ArCase "${sec}: AR20 a profile with no role_arn is 'it has no role_arn', and with neither option it says both, in that order (plant ar22-role-arn-not-required)" {
      param($p)
      foreach ($r in $ArRoles) {
        Set-ArSettings (Get-ArSettingsWith $r (Get-ArProfileLines $r -RoleArn $null))
        Add-ArCheck -Problems $p -Label $r -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'it has no role_arn')
        Set-ArSettings (Get-ArSettingsWith $r (Get-ArProfileLines $r -RoleArn $null -Source $null))
        Add-ArCheck -Problems $p -Label "$r, neither" -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'it has no role_arn, it has no source_profile')
      }
    }

    Invoke-ArCase "${sec}: AR21 a role_arn of another account or of the other role is 'its role_arn is another' (plant ar23-role-arn-not-compared)" {
      param($p)
      foreach ($r in $ArRoles) {
        foreach ($other in @(@('another account', (Get-ArRoleArn $r $ArOtherAccount)), @('the other role', (Get-ArRoleArn (Get-ArOtherRole $r))))) {
          Set-ArSettings (Get-ArSettingsWith $r (Get-ArProfileLines $r -RoleArn $other[1]))
          Add-ArCheck -Problems $p -Label "$r, $($other[0])" -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'its role_arn is another')
        }
      }
    }

    Invoke-ArCase "${sec}: AR22 a profile with no source_profile is 'it has no source_profile' (plant ar24-source-profile-not-required)" {
      param($p)
      foreach ($r in $ArRoles) {
        Set-ArSettings (Get-ArSettingsWith $r (Get-ArProfileLines $r -Source $null))
        Add-ArCheck -Problems $p -Label $r -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'it has no source_profile')
      }
    }

    Invoke-ArCase "${sec}: AR23 a source_profile that is either of the two, its own or the other's, is 'its source_profile is one of agentspace''s', and any other name is taken (plant ar25-only-itself-refused)" {
      param($p)
      foreach ($r in $ArRoles) {
        foreach ($source in @($r, (Get-ArOtherRole $r))) {
          Set-ArSettings (Get-ArSettingsWith $r (Get-ArProfileLines $r -Source $source))
          Add-ArCheck -Problems $p -Label "$r from $source" -Answers (New-ArAnswers) -Want (Get-ArProfileFindings $r 'its source_profile is one of agentspace''s')
        }
        Set-ArSettings (Get-ArSettingsWith $r (Get-ArProfileLines $r -Source "$ArMarker-source"))
        Add-ArCheck -Problems $p -Label "$r from another name" -Answers (New-ArAnswers) -Want (Get-ArFindings)
      }
    }

    Invoke-ArCase "${sec}: AR24 -Check with neither role and no settings file says each of the four is not there, exits 1, asks only for the caller and the two roles, and makes no file and no folder (plant ar26-check-makes-the-folder)" {
      param($p)
      $answers = New-ArAnswers
      foreach ($r in $ArRoles) { $answers["iam get-role $r"] = New-ArNoRole $r }
      $want = Get-ArFindings -RcRole 'it is not there' -SkRole 'it is not there' -RcProfile 'it is not there' -SkProfile 'it is not there'
      $calls = @($ArIdentityCall) + @(Get-ArRoleCalls $Rc -NotThere) + @(Get-ArRoleCalls $Sk -NotThere)
      Set-ArSettings $null
      Add-ArCheck -Problems $p -Label 'Nothing there' -Answers $answers -Want $want -Calls $calls
      Set-ArSettings ''
      Add-ArCheck -Problems $p -Label 'An empty settings file' -Answers $answers -Want $want -Calls $calls
      Set-ArSettings $null
      Add-ArCheck -Problems $p -Label 'The roles there and no settings file' -Answers (New-ArAnswers) -Want (Get-ArFindings -RcProfile 'it is not there' -SkProfile 'it is not there')
    }

    # ================ -Check: the forms of a settings file ================
    Invoke-ArCase "${sec}: AR25 a settings file with LF, CR or mixed line endings, no last line ending, a byte order mark, text that is not UTF-8, or comments, a commented-out option among them, is read as it stands (plants ar27-only-lf-ends-a-line, ar28-indented-comment-read-as-a-next-line)" {
      param($p)
      $all = @($ArBefore) + @(Get-ArProfileLines $Rc) + @(Get-ArProfileLines $Sk)
      $utf8 = [Text.UTF8Encoding]::new($false)
      $mixed = ''
      for ($i = 0; $i -lt $all.Count; $i++) { $mixed += $all[$i] + @("`r`n", "`n")[$i % 2] }
      $withComments = @($ArBefore) + @(
        "[profile $Rc]", "# role_arn = $(Get-ArRoleArn $Rc $ArOtherAccount)", "; source_profile = $Sk", '',
        "role_arn = $(Get-ArRoleArn $Rc)", "  # $ArMarker-indented", "# $ArMarker-between", 'source_profile = default', "`t; $ArMarker-indented", "output = $ArMarker-in-ours", '',
        "# [profile $Sk]", "; [profile $Rc]", ''
      ) + @(Get-ArProfileLines $Sk)
      [byte[]]$bom = @(0xEF, 0xBB, 0xBF) + $utf8.GetBytes((Join-ArLines $all))
      [byte[]]$latin = $utf8.GetBytes('# Not UTF-8: ') + [byte[]]@(0xFF, 0xFE, 0xE9, 0x0D, 0x0A) + $utf8.GetBytes((Join-ArLines $all))
      foreach ($row in @(
          @('LF', (Join-ArLines $all "`n")), @('CR', (Join-ArLines $all "`r")), @('Mixed endings', $mixed),
          @('No last line ending', ((@($all | Select-Object -SkipLast 1)) -join "`r`n")),
          @('A byte order mark', $bom), @('Text that is not UTF-8', $latin), @('Comments', (Join-ArLines $withComments))
        )) {
        Set-ArSettings $row[1]
        Add-ArCheck -Problems $p -Label $row[0] -Answers (New-ArAnswers) -Want (Get-ArFindings)
      }
    }

    Invoke-ArCase "${sec}: AR26 a header in quotes, with more blanks or with text after its bracket is the profile's header, and a file with an indented one is refused before any call, exit 1, and nothing changed (plants ar29-indented-header-let-by, ar30-quoted-header-missed)" {
      param($p)
      $rcBody = @("role_arn = $(Get-ArRoleArn $Rc)", 'source_profile = default', '')
      $skBody = @("role_arn = $(Get-ArRoleArn $Sk)", 'source_profile = default', '')
      Set-ArSettings (Get-ArSettingsText -RcLines (@("[profile `"$Rc`"]") + $rcBody) -SkLines (@("[profile '$Sk']") + $skBody))
      Add-ArCheck -Problems $p -Label 'Quoted' -Answers (New-ArAnswers) -Want (Get-ArFindings)
      Set-ArSettings (Get-ArSettingsText -RcLines (@("[profile    $Rc   ]") + $rcBody) -SkLines (@("[profile`t$Sk] # $ArMarker-header") + $skBody))
      Add-ArCheck -Problems $p -Label 'Blanks and text after the bracket' -Answers (New-ArAnswers) -Want (Get-ArFindings)
      foreach ($r in $ArRoles) {
        # The indented line stands right after a header with no option, so that it is no option's next line. The AWS CLI
        # takes it for a header and agentspace's programs do not, so a second one would break the file.
        Set-ArSettings (Get-ArSettingsWith $r @('[profile empty]', "  [profile $r]", "role_arn = $(Get-ArRoleArn $r)", 'source_profile = default', ''))
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers (New-ArAnswers)
        Add-ArForm $p "$r, indented" $run $cannotChange
        Add-ArNeverStarted $p "$r, indented" $run
        Add-ArUnchanged $p "$r, indented" $before
      }
    }

    Invoke-ArCase "${sec}: AR27 an option's name is read without regard to case, with = or : and any blanks around either (plant ar31-option-name-by-case)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText -RcLines @("[profile $Rc]", "ROLE_ARN : $(Get-ArRoleArn $Rc)", 'Source_Profile:default', '') -SkLines @("[profile $Sk]", "Role_Arn=$(Get-ArRoleArn $Sk)", "source_PROFILE`t=   default   ", ''))
      Add-ArCheck -Problems $p -Label 'Other cases and separators' -Answers (New-ArAnswers) -Want (Get-ArFindings)
    }

    # ================ Settings files that are refused ================
    Invoke-ArCase "${sec}: AR28 a header of either profile that stands twice, in one form or in two, refuses -Check with the one line before any call, exit 1, and nothing changed (plant ar32-first-of-two-headers)" {
      param($p)
      foreach ($r in $ArRoles) {
        foreach ($second in @("[profile $r]", "[profile `"$r`"]")) {
          $label = "$r, then $second"
          Set-ArSettings (Join-ArLines (@($ArBefore) + @(Get-ArProfileLines $Rc) + @(Get-ArProfileLines $Sk) + @($second, "output = $ArMarker-twice", '')))
          $before = Get-ArState
          $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers (New-ArAnswers)
          Add-ArForm $p $label $run $cannotChange
          Add-ArNeverStarted $p $label $run
          Add-ArUnchanged $p $label $before
        }
      }
    }

    Invoke-ArCase "${sec}: AR29 an option of agentspace's twice in one profile, a NUL byte, a folder at the path and a file that cannot be read each refuse -Check with the one line before any call, exit 1, and nothing changed (plants ar33-unreadable-read-as-empty, ar34-second-option-ignored)" {
      param($p)
      $good = Get-ArSettingsText
      $rows = @(
        @('role_arn twice', (Get-ArSettingsText -RcLines @("[profile $Rc]", "role_arn = $(Get-ArRoleArn $Rc)", "ROLE_ARN = $(Get-ArRoleArn $Rc)", 'source_profile = default', ''))),
        @('source_profile twice', (Get-ArSettingsText -SkLines @("[profile $Sk]", "role_arn = $(Get-ArRoleArn $Sk)", 'source_profile = default', "source_profile = $ArMarker-twice", ''))),
        @('A NUL byte', ($good + "# $([char]0)`r`n"))
      )
      foreach ($row in $rows) {
        Set-ArSettings $row[1]
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers (New-ArAnswers)
        Add-ArForm $p $row[0] $run $cannotChange
        Add-ArNeverStarted $p $row[0] $run
        Add-ArUnchanged $p $row[0] $before
      }
      Set-ArSettings $null
      New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $settings) | Out-Null
      $before = Get-ArState
      $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers (New-ArAnswers)
      Add-ArForm $p 'A folder at the path' $run $cannotChange
      Add-ArNeverStarted $p 'A folder at the path' $run
      Add-ArUnchanged $p 'A folder at the path' $before
      Set-ArSettings $good
      $before = Get-ArState
      # Held with no sharing, so that no other program can open it.
      $held = [IO.File]::Open((Assert-ConformancePath -ConformanceHome $h -Path $settings), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
      try { $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers (New-ArAnswers) } finally { $held.Dispose() }
      Add-ArForm $p 'A file that cannot be read' $run $cannotChange
      Add-ArNeverStarted $p 'A file that cannot be read' $run
      Add-ArUnchanged $p 'A file that cannot be read' $before
    }

    # ================ Where the settings file is ================
    Invoke-ArCase "${sec}: AR30 with AWS_CONFIG_FILE unset the settings file is .aws\config of the user's folder (plant ar35-default-place-wrong)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText) $dotAws
      Add-ArCheck -Problems $p -Label 'The file in its default place' -Answers (New-ArAnswers) -Want (Get-ArFindings) -Extra @{ AWS_CONFIG_FILE = $null }
    }

    Invoke-ArCase "${sec}: AR31 AWS_CONFIG_FILE set and empty, starting with ~, or holding % or a dollar sign, is refused with its one line before any call and never read as the default place (plant ar36-empty-falls-back)" {
      param($p)
      foreach ($row in @(@('Empty', ''), @('A tilde', '~\.aws\config'), @('A percent sign', '%USERPROFILE%\.aws\config'), @('A dollar sign', '$HOME\.aws\config'))) {
        Set-ArSettings (Get-ArSettingsText) $dotAws
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers (New-ArAnswers) -Extra @{ AWS_CONFIG_FILE = $row[1] }
        Add-ArRun $p $row[0] $run 1 '' "$noFullPath`n"
        Add-ArNeverStarted $p $row[0] $run
        Add-ArUnchanged $p $row[0] $before
      }
    }

    # ================ What AWS answers ================
    Invoke-ArCase "${sec}: AR32 an expired sign-in at any of the nine reads gives the operator's own sign-in message, exit 1, and no read after it (plant ar37-expired-is-a-failed-read)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      $expired = 'An error occurred (ExpiredToken) when calling the operation: The security token included in the request is expired'
      $calls = @(Get-ArCalls)
      for ($k = 0; $k -lt $calls.Count; $k++) {
        $words = $calls[$k] -split ' '
        $key = "$($words[0]) $($words[1])"
        if ($words[0] -ceq 'iam') { $key += " $($words[7])" }
        $answers = New-ArAnswers
        $answers[$key] = New-ArStep '' $expired 254
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers $answers
        Add-ArRun $p $key $run 1 '' "$signIn`n"
        Add-ArCalls $p $key $run @($calls | Select-Object -First ($k + 1))
        Add-ArUnchanged $p $key $before
      }
    }

    Invoke-ArCase "${sec}: AR33 a refused read is 'AWS could not be read' with AWS's words on one line, each ARN, account and the user's name masked and no full stop at their end, exit 1, and no read after it (plant ar38-words-not-masked)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      $calls = @(Get-ArCalls)
      for ($k = 0; $k -lt $calls.Count; $k++) {
        $words = $calls[$k] -split ' '
        $key = "$($words[0]) $($words[1])"
        if ($words[0] -ceq 'iam') { $key += " $($words[7])" }
        # The user's name is known only once the caller has been read, so the first read's words do not hold it bare.
        $named = if ($k -eq 0) { '' } else { " for $ArUser" }
        $maskedName = if ($k -eq 0) { '' } else { ' for <user>' }
        $said = "An error occurred (AccessDenied): User: arn:aws:iam::${ArOtherAccount}:user/$ArUser is not authorized$named in ${ArOtherAccount}`nalso`t$ArAccount on $(Get-ArRoleArn $Sk) today."
        $masked = "An error occurred (AccessDenied): User: <arn> is not authorized$maskedName in <account> also <account> on <arn> today"
        $answers = New-ArAnswers
        $answers[$key] = New-ArStep '' $said 254
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers $answers
        Add-ArRun $p $key $run 1 '' "agentspace: AWS could not be read: $masked. Nothing was changed.`n"
        Add-ArCalls $p $key $run @($calls | Select-Object -First ($k + 1))
        Add-ArUnchanged $p $key $before
      }
    }

    Invoke-ArCase "${sec}: AR34 a caller that is the account's root, an assumed role or a federated user, or an answer whose account is not its ARN's, is refused as no IAM user's sign-in, exit 1, after that one call (plant ar39-caller-not-checked)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      foreach ($row in @(
          @('Root', "arn:aws:iam::${ArAccount}:root", $ArAccount),
          @('An assumed role', "arn:aws:sts::${ArAccount}:assumed-role/admin/$ArUser", $ArAccount),
          @('A federated user', "arn:aws:sts::${ArAccount}:federated-user/$ArUser", $ArAccount),
          @('Another account beside the ARN', $ArUserArn, $ArOtherAccount)
        )) {
        $answers = New-ArAnswers
        $answers['sts get-caller-identity'] = New-ArIdentity -Arn $row[1] -Account $row[2]
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers $answers
        Add-ArRun $p $row[0] $run 1 '' "$notUser`n"
        Add-ArCalls $p $row[0] $run @($ArIdentityCall)
        Add-ArUnchanged $p $row[0] $before
      }
    }

    Invoke-ArCase "${sec}: AR35 a list that says it is truncated, or an answer without the member it needs, is a read that failed, never a guess: exit 1, the one line, and no read after it (plants ar40-truncated-taken-whole, ar41-missing-member-is-empty)" {
      param($p)
      Set-ArSettings (Get-ArSettingsText)
      $calls = @(Get-ArCalls)
      $rows = foreach ($r in $ArRoles) {
        , @("iam list-role-policies $r", 'truncated', ('{"PolicyNames":["' + $r + '"],"IsTruncated":true,"Marker":"more"}'))
        , @("iam list-attached-role-policies $r", 'truncated', '{"AttachedPolicies":[],"IsTruncated":true,"Marker":"more"}')
        , @("iam get-role $r", 'no Role', '{}')
        , @("iam list-role-policies $r", 'no PolicyNames', '{}')
        , @("iam get-role-policy $r", 'no PolicyDocument', ('{"RoleName":"' + $r + '","PolicyName":"' + $r + '"}'))
        , @("iam list-attached-role-policies $r", 'no AttachedPolicies', '{}')
      }
      foreach ($row in $rows) {
        $label = "$($row[0]), $($row[1])"
        $answers = New-ArAnswers
        $answers[$row[0]] = New-ArStep $row[2]
        $parts = $row[0] -split ' '
        $at = 0
        for ($i = 0; $i -lt $calls.Count; $i++) {
          $words = $calls[$i] -split ' '
          if ($words[1] -ceq $parts[1] -and $words[0] -ceq 'iam' -and $words[7] -ceq $parts[2]) { $at = $i; break }
        }
        $before = Get-ArState
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Check') -Answers $answers
        Add-ArForm $p $label $run $notRead
        Add-ArCalls $p $label $run @($calls | Select-Object -First ($at + 1))
        Add-ArUnchanged $p $label $before
      }
    }

    # ================ What was never printed ================
    Invoke-ArCase "${sec}: AR37 with cli_history enabled in the profile the program signs in by, in the source_profile or in one of the two, -Check says so first, by one line each, with -Quiet too, and it is no difference: exit 0 (plant ar43-history-not-warned-of)" {
      param($p)
      $history = { param([string]$Which, [string]$With) "Warning: The AWS CLI writes the sessions of agentspace's roles to its history file, since cli_history is enabled in the profile $Which. Turn it off with: aws configure set cli_history disabled$With`n" }
      $plain = & $history 'you sign in by' ''
      $source = & $history 'agentspace''s profiles name as their source_profile' ' --profile <that profile>'
      $stacks = & $history $Sk " --profile $Sk"
      $on = 'cli_history = enabled'
      $skOn = @("[profile $Sk]", $on) + @(Get-ArProfileLines $Sk | Select-Object -Skip 1)
      $rcAway = @(Get-ArProfileLines $Rc -Source 'away')
      $skAway = @(Get-ArProfileLines $Sk -Source 'away')
      foreach ($row in @(
          @('The default profile', (Join-ArLines (@('[default]', $on, '') + @(Get-ArProfileLines $Rc) + @(Get-ArProfileLines $Sk))), $plain),
          @('The stacks profile', (Join-ArLines (@('[default]', '') + @(Get-ArProfileLines $Rc) + $skOn)), $stacks),
          @('Both', (Join-ArLines (@('[default]', $on, '') + @(Get-ArProfileLines $Rc) + $skOn)), ($plain + $stacks)),
          @('The source_profile', (Join-ArLines (@('[default]', '', '[profile away]', $on, '') + $rcAway + $skAway)), $source),
          @('Off, and in a profile nothing uses', (Join-ArLines (@('[default]', 'cli_history = disabled', '', '[profile other]', $on, '') + @(Get-ArProfileLines $Rc) + @(Get-ArProfileLines $Sk))), '')
        )) {
        Set-ArSettings $row[1]
        foreach ($quiet in @(@(), @('-Quiet'))) {
          $label = "$($row[0]) $quiet".TrimEnd()
          $before = Get-ArState
          $run = Invoke-ArRun -Arguments (@('aws-roles', '-Check') + $quiet) -Answers (New-ArAnswers)
          Add-ArRun $p $label $run 0 '' ($row[2] + (Get-ArFindings))
          Add-ArUnchanged $p $label $before
        }
      }
    }

    # ================ Making and -Remove whole, with -Confirm ================
    # A call's document is one argument of compact JSON, so a call is compared up to it.
    $head = { param($Call) $Call -creplace ' --(assume-role-)?policy-document .*\z', '' }
    $question = 'Type yes to make them'
    Invoke-ArCase "${sec}: AR38 -Confirm agentspace-stacks with no console makes both roles and then both profiles: every change is listed and nothing asked, the calls are in order, each policy's document arrives, the settings file has the two profiles below what was there, and a copy of the old file is beside it, exit 0 (plant ar45-confirm-not-taken)" {
      param($p)
      Set-ArSettings (Join-ArLines $ArBefore)
      $old = [IO.File]::ReadAllBytes($settings)
      $answers = New-ArAnswers
      foreach ($r in $ArRoles) {
        $answers["iam get-role $r"] = New-ArNoRole $r
        $answers["iam create-role $r"] = New-ArStep '{}'
        $answers["iam put-role-policy $r"] = New-ArStep '{}'
      }
      $run = Invoke-ArRun -Arguments @('aws-roles', '-Confirm', $Sk) -Answers $answers
      # The changes it lists are the one place where the user's ARN stands (D215 U4), so AR36 does not read this run.
      [void]$script:ArRuns.Remove($run)
      if ($run.TimedOut -or $run.ExitCode -ne 0) { $p.Add("exit $($run.ExitCode), not 0") }
      Add-ArText $p 'Making' 'stdout' $run.Stdout ''
      if ($run.Stderr.Contains($question)) { $p.Add('It asked') }
      $lines = @($run.Stderr -split "`n" | Where-Object { $_ -cmatch '\A(These changes|\d+\. |Done: |The two )' })
      $want = @(
        'These changes will be made:',
        "1. Make the role $Rc. $ArUserArn alone may take it, for an hour at a time.", "2. Give the role $Rc these rights and no others:",
        "3. Make the role $Sk. $ArUserArn alone may take it, for an hour at a time.", "4. Give the role $Sk these rights and no others:",
        "5. Add the profile $Rc to ${settings}:", "6. Add the profile $Sk to ${settings}:"
      ) + @(1..6 | ForEach-Object { "Done: $_ of 6." }) + @('The two AWS roles and their profiles are made. A new role can take a minute to work everywhere in AWS.')
      Add-ArText $p 'Making' 'the lines of its changes' ($lines -join "`n") ($want -join "`n")
      $calls = @($ArIdentityCall) + @(Get-ArRoleCalls $Rc -NotThere) + @(Get-ArRoleCalls $Sk -NotThere) + @(foreach ($r in $ArRoles) {
          "iam create-role --region us-east-2 --output json --role-name $r --max-session-duration 3600"
          "iam put-role-policy --region us-east-2 --output json --role-name $r --policy-name $r"
        })
      Add-ArCalls $p 'Making' ([pscustomobject]@{ Calls = @($run.Calls | ForEach-Object { & $head $_ }) }) $calls
      foreach ($sid in @('TheTwoDocuments', 'NeverAgentspacesOwnTwoRoles', 'TheRoleAStoppingAlarmNeeds')) {
        if (@($run.Calls | Where-Object { $_.Contains($sid) }).Count -ne 1) { $p.Add("The statement $sid did not arrive in one call") }
      }
      $added = "`r`n" + (Join-ArLines @(Get-ArProfileLines $Rc | Where-Object { $_ })) + "`r`n" + (Join-ArLines @(Get-ArProfileLines $Sk | Where-Object { $_ }))
      $wanted = [Text.UTF8Encoding]::new($false).GetString($old) + $added
      if ([IO.File]::ReadAllText($settings) -cne $wanted) { $p.Add('The settings file is not what was there and the two profiles') }
      $copies = @(Get-ChildItem -LiteralPath (Split-Path $settings) -Name | Where-Object { $_ -cmatch '\Aconfig\.agentspace-\d{8}T\d{6}Z\z' })
      if ($copies.Count -ne 1) { $p.Add("$($copies.Count) copies of the old file, not one") }
      elseif ([Convert]::ToHexString([IO.File]::ReadAllBytes((Join-Path (Split-Path $settings) $copies[0]))) -cne [Convert]::ToHexString($old)) { $p.Add('The copy is not the old file') }
    }

    Invoke-ArCase "${sec}: AR39 -Remove -Confirm agentspace-stacks with no console takes both profiles out and then deletes both roles, in that order, with nothing asked, exit 0; and a role that AWS will not delete ends it with exit 1 and the one line that says how to remove the rest (plant ar45-confirm-not-taken)" {
      param($p)
      $removing = { param($r)
        "iam delete-role-policy --region us-east-2 --output json --role-name $r --policy-name $r"
        "iam delete-role --region us-east-2 --output json --role-name $r"
      }
      $reads = @($ArIdentityCall) + @(Get-ArRoleCalls $Rc -NoPolicy) + @(Get-ArRoleCalls $Sk -NoPolicy)
      foreach ($refused in @($false, $true)) {
        $label = if ($refused) { 'A delete that is refused' } else { 'Removing' }
        Set-ArSettings (Get-ArSettingsText)
        $answers = New-ArAnswers
        foreach ($r in $ArRoles) { foreach ($o in 'delete-role-policy', 'delete-role') { $answers["iam $o $r"] = New-ArStep } }
        if ($refused) { $answers["iam delete-role $Rc"] = New-ArStep '' "An error occurred (AccessDenied) when calling the DeleteRole operation: User: $ArUserArn may not" 254 }
        $run = Invoke-ArRun -Arguments @('aws-roles', '-Remove', '-Confirm', $Sk) -Answers $answers
        $text = "These changes will be made:`n1. Take the profiles $Rc and $Sk out of $settings.`n2. Delete the role $Rc and its rights.`n3. Delete the role $Sk and its rights.`nDone: 1 of 3.`n"
        if ($refused) {
          Add-ArRun $p $label $run 1 '' ($text + "agentspace: Change 2 of 3 failed: An error occurred (AccessDenied) when calling the DeleteRole operation: User: <arn> may not. 1 were made; run aws-roles -Remove again to remove the rest.`n")
          Add-ArCalls $p $label $run ($reads + @(& $removing $Rc))
        } else {
          Add-ArRun $p $label $run 0 '' ($text + "Done: 2 of 3.`nDone: 3 of 3.`nThe two profiles and the two AWS roles are gone. agentspace calls AWS as your own sign-in.`n")
          Add-ArCalls $p $label $run ($reads + @(& $removing $Rc) + @(& $removing $Sk))
        }
        if ([IO.File]::ReadAllText($settings).Contains('agentspace-')) { $p.Add("${label}: a profile is left") }
      }
    }

    Invoke-ArCase "${line}: AR40 a -Confirm that names anything but agentspace-stacks, byte for byte, and one beside -Check, are refused before any call, exit 1, and nothing changed (plant ar44-confirm-any-value)" {
      param($p)
      Set-ArSettings (Join-ArLines $ArBefore)
      $before = Get-ArState
      foreach ($base in @(@('aws-roles'), @('aws-roles', '-Remove'))) {
        foreach ($given in @('x', 'Agentspace-Stacks', $Rc, 'yes')) {
          $a = @($base) + @('-Confirm', $given)
          $run = Invoke-ArRun -Arguments $a -Answers (New-ArAnswers)
          Add-ArRun $p ($a -join ' ') $run 1 '' "agentspace: -Confirm '$given' is not 'agentspace-stacks'; nothing was changed.`n"
          Add-ArNeverStarted $p ($a -join ' ') $run
        }
      }
      $run = Invoke-ArRun -Arguments @('aws-roles', '-Check', '-Confirm', $Sk) -Answers (New-ArAnswers)
      Add-ArRun $p 'With -Check' $run 1 '' "agentspace: -Check and -Confirm cannot be given together.`n"
      Add-ArNeverStarted $p 'With -Check' $run
      Add-ArUnchanged $p 'After them all' $before
    }

    Invoke-ArCase "${sec}: AR36 no output of any run above but AR38's, which lists the changes, holds a made-up account, ARN or user's name, or a value of the settings file (plants ar38-words-not-masked, ar42-value-printed)" {
      param($p)
      if ($script:ArRuns.Count -eq 0) { $p.Add('No run was made') }
      foreach ($held in @(@('the account', $ArAccount), @('the other account', $ArOtherAccount), @('an ARN', 'arn:'), @('the user''s name', $ArUser), @('a value of the settings file', $ArMarker))) {
        $count = @($script:ArRuns | Where-Object { $_.Stdout.Contains($held[1]) -or $_.Stderr.Contains($held[1]) }).Count
        if ($count -gt 0) { $p.Add("$count of $($script:ArRuns.Count) runs printed $($held[0])") }
      }
    }
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-aws-roles.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
