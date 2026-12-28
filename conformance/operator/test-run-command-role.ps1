#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of Run Command through the small role (E1.13-T01-S05, #0509; D195), run through the test seam
# (docs/operator.md, "The test seam"): which call carries `--profile agentspace-run-command`, what `sync`, a
# provisioning run, a person's `up` and the ProxyCommand make of a command AWS refused, and the note a provisioning
# run refused that way leaves in the host's folder. The notes of the other causes are test-setup-note.ps1's (#0529);
# the guard's part is test-run-command-guard.ps1; the lease CLI's reading of the note is
# ..\lease-cli\test-run-refused-note.ps1; retire's removal of it is in test-unmet-host-retire.ps1.
#
# A build before #0509 reports a FAIL for every result but those that show behavior it already has. A build of the
# story MUST pass every result line.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) holding a host registry
# with swimcoach's host and the host `agentspace`, and the stand-ins of host-provision-common.ps1, whose `aws` logs
# every call with all its arguments and answers from a list for each `<service> <operation>`. A case makes the
# profile by writing a made-up AWS CLI settings file in its home: at the harness's AWS_CONFIG_FILE path, or at
# .aws\config with that variable unset. No real settings file is read or written, and no real AWS call is made.
# The made-up file holds marker texts that MUST NOT appear in any output, log or note.
#
# A command refused in its result is `Status` Failed with `StatusDetails` AccessDenied; one refused at the send is a
# `send-command` that exits non-zero with the AWS CLI's words.
#
# The provisioning runs whose patch check is refused, and the one whose resync is, are of a windows/amd64 host (#0647):
# only there does a full run still send its patch check from the laptop. A linux host is set up over two connections,
# and its script waits for its own patch run. The quick start and the run that fails at its bootstrap stay linux ones.
#
# The plants each result names, `rc1` to `rc19`, `rc37`, `rc38`, `rc41` and `rc42`, are in docs/conformance.md, "E1.13-T01-S05's cases and plants";
# `sn1` and `sn2`, and what `rc5`, `rc11` and `rc12` now do, are in "E1.14-T01-S08's cases and plants".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every program under test reaches only the stand-ins. A failure reason never quotes a program's
# output, and the instance IDs and the account in the made-up words are made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-run-command-role.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$af = 'operator.md#aws-failures'
$pw = 'operator.md#the-patch-wait'
$pv = 'operator.md#provision'
$uw = 'operator.md#what-up-waits-for'
$cd = 'operator.md#what-a-caller-sees-d1-card-0087'
$hostId = $script:HpHostId
$swId = $script:HpBoxId
$cmdId = $script:HpPatchWaitCommandId
$alias = 'agentspace-host.agentspace'
$profileName = 'agentspace-run-command'
$marker = 'conformance-marker'
function Get-Selected([string]$Name) { $Name -like $Case }

# ---- The made-up settings files -----------------------------------------------------------------------------------
$profileText = "[default]`nregion = us-east-2`n`n[profile $profileName]`nrole_arn = arn:aws:iam::000000000000:role/$marker-role`nsource_profile = $marker-source`n"
# Other profiles, and the profile's header indented, which the AWS CLI reads as more of the value above it.
$otherText = "[default]`nregion = us-east-2`n[profile someone-else]`nregion = us-east-2`n  [profile $profileName]`n# [profile $profileName]`n[profile $profileName-2]`n[$profileName]`n"
# The header with a blank after `[`, which is a section named ` profile ...` to the AWS CLI and so no profile.
$blankText = "[default]`nregion = us-east-2`n`n[ profile $profileName]`nrole_arn = arn:aws:iam::000000000000:role/$marker-role`nsource_profile = $marker-source`n"
# A half-made profile, its header with no role_arn under it, and AWS CLI v2's words for a call through it.
$halfText = "[default]`nregion = us-east-2`n`n[profile $profileName]`nregion = us-east-2`n"
$halfWords = 'Unable to locate credentials. You can configure credentials by running "aws login".'
function Set-RcSettings($H, [string]$Text = $profileText, [string]$Relative = 'no-aws\config') {
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile $Relative) -Text $Text
}

# ---- The answers ---------------------------------------------------------------------------------------------------
function New-Sent { New-HpStep ('{"Command":{"CommandId":"' + $cmdId + '"}}') }
function New-Invocation([string]$Status, [string]$Details, [string]$Output = '') {
  New-HpStep (ConvertTo-Json -Compress -InputObject ([ordered]@{ Status = $Status; StatusDetails = $Details; ResponseCode = $(if ($Status -ceq 'Success') { 0 } else { -1 }); StandardOutputContent = $Output; StandardErrorContent = '' }))
}
function New-Patched { New-Invocation 'Success' 'Success' "patched`n" }
function New-Refused { New-Invocation 'Failed' 'AccessDenied' }
function New-SendFailure([string]$Words) { New-HpStep '' $Words 254 }
# AWS's own error name here ends in a word the lane's common run check takes for a crash, so the made-up words use the
# shorter name, which is a refusal by the same test. The crate's tests hold the longer one.
$denied = "An error occurred (AccessDenied) when calling the SendCommand operation: $marker-denied"
$ordinary = "An error occurred (InternalServerError) when calling the SendCommand operation: $marker-ordinary"
function Get-LaunchTime([double]$MinutesAgo) { [DateTime]::UtcNow.AddMinutes(-$MinutesAgo).ToString("yyyy-MM-dd'T'HH:mm:ss", [Globalization.CultureInfo]::InvariantCulture) + '+00:00' }

# ---- The messages --------------------------------------------------------------------------------------------------
function Get-RefusedStart([string]$Id) { "agentspace: AWS refused the patch check sent to $Id (AccessDenied)." }
function Get-RefusedByRole([string]$Id) { "agentspace: AWS refused the patch check sent to $Id through the $profileName profile (AccessDenied). Check that its role covers this host (README, Rules), then retry." }
function Get-SendRefused([string]$Id, [string]$Words, [switch]$Role) { "agentspace: The patch check could not be sent to $Id$(if ($Role) { " through the $profileName profile" }): $Words" }

# The one problem list for the refusal line among a run's stderr lines. Without the profile the line holds the cause,
# which the implementer words: it names the profile before the sign-in's command.
function Add-RefusalLineProblems($P, $Lines, [string]$Id, [ValidateSet('result', 'result-role', 'send', 'send-role')][string]$Kind, [string]$Words = $denied) {
  if ($Kind -ceq 'result') {
    $start = Get-RefusedStart $Id
    $hit = @($Lines | Where-Object { $_.StartsWith($start, [StringComparison]::Ordinal) })
    if ($hit.Count -ne 1) { $P.Add("Stderr holds $($hit.Count) lines starting 'agentspace: AWS refused the patch check sent to <id> (AccessDenied).', not 1"); return }
    $rest = $Lines[([Array]::IndexOf($Lines, $hit[0]))..($Lines.Count - 1)] -join "`n"
    $iProfile = $rest.IndexOf($profileName, [StringComparison]::Ordinal)
    $iSignIn = $rest.IndexOf('aws login --remote', [StringComparison]::Ordinal)
    if ($iProfile -lt 0) { $P.Add("The cause does not name the $profileName profile") }
    if ($iSignIn -lt 0) { $P.Add('The cause does not name aws login --remote') }
    if ($iProfile -ge 0 -and $iSignIn -ge 0 -and $iSignIn -lt $iProfile) { $P.Add('The cause names the sign-in before the profile') }
    return
  }
  $want = switch ($Kind) {
    'result-role' { Get-RefusedByRole $Id }
    'send' { Get-SendRefused $Id $Words }
    'send-role' { Get-SendRefused $Id $Words -Role }
  }
  if (@($Lines | Where-Object { $_ -ceq $want }).Count -ne 1) { $P.Add("Stderr does not hold, once, the line for a command refused ($Kind)") }
}

# ---- What the stand-in saw -----------------------------------------------------------------------------------------
function Get-AwsOf($Calls, [string]$Operation) { @($Calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'ssm' -and $_['a'][1] -ceq $Operation }) }
# True when the call's arguments hold `--profile agentspace-run-command` right after `--output json`.
function Test-RoleArguments($Call) {
  $a = @($Call['a'])
  $i = [Array]::IndexOf($a, '--output')
  $i -ge 0 -and $i + 3 -lt $a.Count -and $a[$i + 1] -ceq 'json' -and $a[$i + 2] -ceq '--profile' -and $a[$i + 3] -ceq $profileName
}
# Every send carries the profile when -Through, and no send does otherwise; no other call ever does.
function Add-ProfileProblems($P, $Calls, [switch]$Through) {
  $sends = @(Get-AwsOf $Calls 'send-command')
  if ($sends.Count -eq 0) { $P.Add('No ssm send-command was made') }
  foreach ($c in $sends) {
    if ($Through) {
      if (-not (Test-RoleArguments $c)) { $P.Add('A send-command has no --profile agentspace-run-command right after --output json') }
      if (@($c['a'] | Where-Object { $_ -ceq '--profile' }).Count -gt 1) { $P.Add('A send-command holds --profile twice') }
    } elseif (@($c['a']) -ccontains '--profile') { $P.Add('A send-command holds --profile') }
  }
  foreach ($c in @($Calls | Where-Object { $_['kind'] -eq 'aws' -and -not ($_['a'][0] -ceq 'ssm' -and $_['a'][1] -ceq 'send-command') })) {
    if (@($c['a']) -ccontains '--profile') { $P.Add("A call other than send-command, $($c['a'][0]) $($c['a'][1]), holds --profile") }
  }
}
function Add-MarkerProblems($P, [string]$Text, [string]$What) {
  if ($Text.Contains("$marker-role") -or $Text.Contains("$marker-source")) { $P.Add("$What holds text of the settings file") }
}
function Get-NotePath($H, [string]$Name = 'agentspace') { Join-Path (Get-HpHostFolder $H $Name) 'run-refused' }
$refusedSentence = 'AWS refused a command that sets this host up.'
# The note: there, and byte for byte one line of a UTC time of the run, a space, $Sentence and one line feed, so that
# it holds no AWS text and no ID.
function Add-NoteProblems($P, $H, [DateTime]$From, [DateTime]$To, [string]$Sentence = $refusedSentence, [string]$Name = 'agentspace') {
  $f = Get-NotePath $H $Name
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { $P.Add('No run-refused note is in the host''s folder'); return }
  $bytes = [IO.File]::ReadAllBytes($f)
  $text = [Text.Encoding]::UTF8.GetString($bytes)
  $time = if ($text.Length -ge 20) { $text.Substring(0, 20) } else { '' }
  if ($time -cnotmatch $script:HpTimeForm) { $P.Add('The note does not start with a UTC time'); return }
  if (-not (Test-HpSameBytes $bytes ([Text.UTF8Encoding]::new($false).GetBytes("$time $Sentence`n")))) { $P.Add('The note is not, byte for byte, the time, a space, the cause''s sentence and one line feed') }
  if (-not (Test-HpTimeBetween $time $From $To)) { $P.Add('The note''s time is not the run''s') }
}

# ---- The homes -----------------------------------------------------------------------------------------------------
# Both hosts ready, with a CLAUDE.md and a fake localswim receipt, and sync's scenario.
function Initialize-RcHome {
  param($H, $S, [object[]]$Send = @((New-Sent)), [object[]]$Get = @((New-Patched)), [string]$Launch = '2020-01-01T00:00:00+00:00')
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $swId -Records @((New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z')))
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
  Set-RcScenario $H $S $Send $Get $Launch
}
function Set-RcScenario($H, $S, [object[]]$Send, [object[]]$Get, [string]$Launch = '2020-01-01T00:00:00+00:00') {
  Set-HpScenario -H $H -S $S -Scenario @{ aws = @{
      'ec2 describe-instances'            = @((New-HpDescribe 'running' $Launch))
      'ssm describe-instance-information' = @((New-HpStep '{"InstanceInformationList":[{"PingStatus":"Online"}]}'))
      'ssm send-command'                  = $Send
      'ssm get-command-invocation'        = $Get
    }
  }
}
# The scenario of a provisioning run for the host `agentspace`, which is new unless -Ready.
function Set-RcProvisionScenario {
  param($H, $S, [object[]]$Send = @((New-Sent)), [object[]]$Get = @((New-Patched)), [switch]$Ready, [object[]]$Rules = @((Get-HpBootstrapRule)), [string]$Launch = '')
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists:$Ready
  if ($Launch) { $aws['ec2 describe-instances'] = @((New-HpDescribe 'running' $Launch)) }
  $aws['ssm describe-instance-information'] = @((New-HpStep '{"InstanceInformationList":[{"PingStatus":"Online"}]}'))
  $aws['ssm send-command'] = $Send
  $aws['ssm get-command-invocation'] = $Get
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = $Rules }
}
function Initialize-RcProvisionHome {
  param($H, $S, [switch]$Ready)
  $records = @()
  if ($Ready) { $records = @((New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z')) }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $swId -Records $records)
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
}
# The windows/amd64 host of the runs whose patch check the laptop sends. Its record is `creating` and its stack is there,
# so that a failed run records it `failed`.
$winName = 'agentspace.windows-amd64'
$winStack = 'agentspace-windows-amd64-host-agentspace'
$winRun = @('provision', '-Host', 'agentspace', '-Platform', 'windows/amd64')
$winHead = 'run begun,deploy done,start done,'
function Initialize-RcWinHome($H) {
  $record = '{"project":"agentspace","platform":"windows/amd64","stack":"' + $winStack + '","state":"creating","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $swId -Records @($record))
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
}
function Set-RcWinScenario {
  param($H, $S, [object[]]$Send = @((New-Sent)), [object[]]$Get = @((New-Patched)), [object[]]$Rules = @())
  $describe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = @{ AvailabilityZone = 'us-east-2a' } }) }) })
  $aws = @{
    'cloudformation describe-stacks'    = @((New-HpStack $winStack 'UPDATE_COMPLETE' $hostId 'm8a.4xlarge'))
    'cloudformation deploy'             = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'            = @($describe)
    'ssm describe-instance-information' = @((New-HpStep '{"InstanceInformationList":[{"PingStatus":"Online"}]}'))
    'ssm send-command'                  = $Send
    'ssm get-command-invocation'        = $Get
  }
  Set-HpScenario -H $H -S $S -LockProject $winName -Scenario @{ aws = $aws; rules = $Rules }
}
function Invoke-Sync($H, $S, [string[]]$Arguments = @('sync', '-Host', 'agentspace'), [hashtable]$Extra = @{}) { Invoke-HpOperator -H $H -S $S -Arguments $Arguments -Extra $Extra }

# ---- 1 to 3. The profile ---------------------------------------------------------------------------------------------
if (Get-Selected 'profile-used') {
  $name = "${af}: with the agentspace-run-command profile in the AWS CLI's settings, ssm send-command alone carries --profile agentspace-run-command, right after --output json, with AWS_PROFILE naming another; reading the result and every other call carry no --profile (plants rc1-no-profile, rc37-read-carries-role)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcSettings $h
    $r = Invoke-Sync $h $s -Extra @{ AWS_PROFILE = 'conformance-other' }
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-ProfileProblems $p $calls -Through
    $reads = @(Get-AwsOf $calls 'get-command-invocation')
    if ($reads.Count -ne 1) { $p.Add("There were $($reads.Count) get-command-invocation calls, not 1") }
    elseif ((@($reads[0]['a']) -join "`n") -cne (@(Get-HpPatchWaitCalls $hostId)[2] -join "`n")) { $p.Add('get-command-invocation does not have the arguments of Calls by command') }
    Add-MarkerProblems $p $r.Stderr 'Stderr'
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'profile-absent') {
  $name = "${af}: with a settings file that holds other profiles, the header indented, commented out, with a longer name and without the word profile, no call carries --profile, and ssm send-command has its arguments of Calls by command (plant rc2-profile-unasked)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcSettings $h $otherText
    $r = Invoke-Sync $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-ProfileProblems $p $calls
    $sends = @(Get-AwsOf $calls 'send-command')
    $want = @(Get-HpPatchWaitCalls $hostId)[1]
    if ($sends.Count -eq 1) {
      $got = @($sends[0]['a'])
      if ($got.Count -ne $want.Count -or ($got[0..($got.Count - 2)] -join "`n") -cne ($want[0..($want.Count - 2)] -join "`n")) { $p.Add('send-command does not have the arguments of Calls by command') }
    } else { $p.Add("There were $($sends.Count) send-command calls, not 1") }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'profile-home') {
  $name = "${af}: with AWS_CONFIG_FILE unset, the profile in .aws\config under USERPROFILE is found, and ssm send-command carries it (plant rc3-env-file-only)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcSettings $h $profileText '.aws\config'
    $r = Invoke-Sync $h $s -Extra @{ AWS_CONFIG_FILE = $null }
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-ProfileProblems $p $calls -Through
    Write-HpProblems $name $p
  }
}

if (Get-Selected 'profile-blank') {
  $name = "${af}: a header with a blank after its [ is no profile: no call carries --profile (plant rc2-profile-unasked)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcSettings $h $blankText
    $r = Invoke-Sync $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-ProfileProblems $p $calls
    Write-HpProblems $name $p
  }
}

# ---- A refusal in a provisioning run ----------------------------------------------------------------------------------
$forms = @(
  @{ Key = 'provision-result'; Kind = 'result'; Role = $false; Send = $false; Say = 'in its result, without the profile'; Tag = '(plants rc4-result-not-refused, rc5-no-note, rc6-signin-first, sn2-step-before-refused)' }
  @{ Key = 'provision-result-role'; Kind = 'result-role'; Role = $true; Send = $false; Say = 'in its result, through the profile'; Tag = '(plants rc4-result-not-refused, rc5-no-note, rc37-read-carries-role, sn2-step-before-refused)' }
  @{ Key = 'provision-send'; Kind = 'send'; Role = $false; Send = $true; Say = 'at the send, without the profile'; Tag = '(plants rc5-no-note, rc7-send-not-refused, sn2-step-before-refused)' }
  @{ Key = 'provision-send-role'; Kind = 'send-role'; Role = $true; Send = $true; Say = 'at the send, through the profile'; Tag = '(plants rc5-no-note, rc7-send-not-refused, rc38-plain-retry, sn2-step-before-refused)' }
  @{ Key = 'provision-half-made'; Kind = 'send-role'; Role = $true; Send = $true; Half = $true; Say = "at the send, through a half-made profile, in AWS CLI v2's words that it found no credentials, which the log names the profile for and not a lost sign-in"; Tag = '(plants rc1-no-profile, rc5-no-note, rc7-send-not-refused, rc38-plain-retry, rc41-half-made-is-sign-in, sn2-step-before-refused)' }
)
foreach ($f in $forms) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${pv}: a patch check refused $($f.Say), fails the provisioning run of a windows/amd64 host at that first check with its own message, no second check and no bootstrap; the log's sync line is failed, the host is recorded failed, and run-refused holds the time and no AWS text or ID $($f.Tag)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcWinHome $h
    $words = if ($f.Half) { $halfWords } else { $denied }
    if ($f.Half) { Set-RcSettings $h $halfText }
    elseif ($f.Role) { Set-RcSettings $h }
    if ($f.Send) { Set-RcWinScenario $h $s -Send @((New-SendFailure $words), (New-Sent)) }
    else { Set-RcWinScenario $h $s -Get @((New-Refused), (New-Patched)) }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments $winRun -Timeout 180
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-RefusalLineProblems $p $lines $hostId $f.Kind $words
    Add-ProfileProblems $p $calls -Through:$f.Role
    $sends = @(Get-AwsOf $calls 'send-command').Count
    $reads = @(Get-AwsOf $calls 'get-command-invocation').Count
    $wantReads = if ($f.Send) { 0 } else { 1 }
    if ($sends -ne 1) { $p.Add("There were $sends send-command calls, not 1") }
    if ($reads -ne $wantReads) { $p.Add("There were $reads get-command-invocation calls, not $wantReads") }
    if (@($calls | Where-Object { $_['kind'] -eq 'scp' -and @($_['a'] | Where-Object { $_ -match 'bootstrap' }).Count -gt 0 }).Count -ne 0) { $p.Add('The run went on to bootstrap') }
    $log = Read-HpLog $h $winName
    if ((Get-HpLogShape $log) -cne "${winHead}sync failed") { $p.Add("The log's lines are not: ${winHead}sync failed") }
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'failed') { $p.Add('The host is not recorded failed') }
    Add-NoteProblems $p $h $t0 $t1 -Name $winName
    if ($f.Half) {
      if (@($log.Lines | Where-Object { $_.Step -ceq 'sync' -and $_.Outcome -ceq 'failed' -and $_.Rest.Contains("through the $profileName profile") }).Count -ne 1) { $p.Add('The log''s sync failed line does not name the profile') }
      if (@($log.Lines | Where-Object { $_.Rest.Contains('sign-in has expired') }).Count -ne 0) { $p.Add('The log holds the lost sign-in message') }
      if ($r.Stderr.Contains('sign-in has expired')) { $p.Add('Stderr holds the lost sign-in message') }
    }
    Add-MarkerProblems $p $r.Stderr 'Stderr'
    if ($null -ne $log.Bytes) { Add-MarkerProblems $p ([Text.Encoding]::UTF8.GetString($log.Bytes)) 'provision.log' }
    Write-HpProblems $name $p
  }
}

# ---- 8. sync -All goes on --------------------------------------------------------------------------------------------
if (Get-Selected 'sync-all') {
  $name = "${pw}: sync -All fails the host whose patch check was refused and goes on to the next, which it patches, and exits 1 (plant rc4-result-not-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s -Get @((New-Refused), (New-Patched))
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-All') -Timeout 180
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if (@($lines | Where-Object { $_.Contains("AWS refused the patch check sent to $swId (AccessDenied).") }).Count -ne 1) { $p.Add('The first host''s refusal is not reported once') }
    if ($lines -cnotcontains "Patched: $hostId") { $p.Add('The second host was not patched') }
    if ($lines -ccontains "Patched: $swId") { $p.Add('The refused host is reported patched') }
    Write-HpProblems $name $p
  }
}

# ---- 9. Every wording of a role that cannot be taken ------------------------------------------------------------------------
if (Get-Selected 'role-words') {
  $name = "${af}: through the profile, each of the AWS CLI's ways to say the role cannot be taken fails sync at its first send with the CLI's words, and nothing is sent with the plain sign-in in its place (plants rc8-profile-words-missed, rc38-plain-retry)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $words = @(
      "The config profile ($profileName) could not be found",
      "The source_profile `"x`" referenced in the profile `"$profileName`" does not exist.",
      "The profile `"$profileName`" contains both source_profile and credential_source.",
      'Partial credentials found in assume-role, missing: source_profile or credential_source',
      'The source profile "x" must have credentials.',
      "An error occurred (AccessDenied) when calling the AssumeRole operation: $marker-denied"
    )
    Initialize-RcHome $h $s
    Set-RcSettings $h
    $p = New-HpProblems
    $n = 0
    foreach ($w in $words) {
      $n++
      Set-RcScenario $h $s @((New-SendFailure $w), (New-Sent)) @((New-Patched))
      $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace') -Timeout 90
      $calls = @(Get-HpCalls $s)
      if ($r.TimedOut -or $r.ExitCode -ne 1) { $p.Add("Wording ${n}: sync did not exit 1 at once") }
      $lines = Get-HpLines $r.Stderr
      if (@($lines | Where-Object { $_ -ceq (Get-SendRefused $hostId $w -Role) }).Count -ne 1) { $p.Add("Wording ${n}: stderr does not hold the line for a command refused at the send, once") }
      if (@(Get-AwsOf $calls 'send-command').Count -ne 1) { $p.Add("Wording ${n}: there was not exactly 1 send-command") }
      else { Add-ProfileProblems $p $calls -Through }
    }
    Write-HpProblems $name $p
  }
}

# ---- 10. What is not a refusal -----------------------------------------------------------------------------------------------
if (Get-Selected 'not-refused') {
  $name = "${pw}: a send that fails for another reason, and a command that ends Failed with StatusDetails Failed, are asked again as before, and sync exits 0 once the host answers patched (plant rc9-any-failed-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s -Send @((New-SendFailure $ordinary), (New-Sent)) -Get @((New-Invocation 'Failed' 'Failed'), (New-Patched))
    Set-RcSettings $h
    $r = Invoke-Sync $h $s
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if ($lines -cnotcontains "Patched: $hostId") { $p.Add('Patched: <id> was not printed') }
    if (@($lines | Where-Object { $_ -match 'AWS refused|could not be sent' }).Count -ne 0) { $p.Add('A refusal was reported') }
    if (@(Get-AwsOf $calls 'send-command').Count -ne 3) { $p.Add('There were not 3 send-command calls') }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'words-without-profile') {
  $name = "${af}: without the profile, a send that fails naming source_profile or the profile's name is no refusal: it is asked again (plant rc10-words-without-profile)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s -Send @((New-SendFailure 'The source profile "x" must have credentials.'), (New-SendFailure "The config profile ($profileName) could not be found"), (New-Sent))
    $r = Invoke-Sync $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if (@(Get-AwsOf $calls 'send-command').Count -ne 3) { $p.Add('There were not 3 send-command calls') }
    Add-ProfileProblems $p $calls
    Write-HpProblems $name $p
  }
}

# ---- 11 to 13. The note's life ------------------------------------------------------------------------------------------------
if (Get-Selected 'note-removed') {
  $name = "${pv}: the next provisioning run of a windows/amd64 host removes the run-refused note of the run before it (plants rc11-note-kept, rc5-no-note)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcWinHome $h
    Set-RcWinScenario $h $s -Get @((New-Refused))
    $r1 = Invoke-HpOperator -H $h -S $s -Arguments $winRun -Timeout 180
    $p = New-HpProblems
    Add-HpRunProblems $p $r1 1
    if (-not (Test-Path -LiteralPath (Get-NotePath $h $winName) -PathType Leaf)) { $p.Add('The refused run wrote no note') }
    Set-RcWinScenario $h $s
    $r2 = Invoke-HpOperator -H $h -S $s -Arguments $winRun -Timeout 180
    Add-HpRunProblems $p $r2 0
    if (Test-Path -LiteralPath (Get-NotePath $h $winName)) { $p.Add('The note is still there after a run that succeeded') }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'note-early') {
  $name = "${pv}: a provisioning run that fails for another reason, its bootstrap, replaces an older run-refused note with one of the bootstrap cause, new in time (plants rc12-note-any-failure, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcProvisionHome $h $s
    Write-HpFile -H $h -Path (Get-NotePath $h) -Text "2026-01-01T00:00:00Z AWS refused a command that sets this host up.`n"
    Set-RcProvisionScenario $h $s -Rules @(@{ kind = 'ssh'; class = 'setup'; lines = @(Get-HpSetupLines -FailAt 'bootstrap' -Why 'it ended with exit code 7') })
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-NoteProblems $p $h $t0 $t1 "This host's setup failed: bootstrap."
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'note-resync') {
  $name = "${pv}: a refusal in a windows/amd64 host's resync after bootstrap is logged as the resync's failure, ends nothing and writes no note: the run exits 0 with the host recorded ready (plant rc13-resync-writes-note)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcWinHome $h
    Set-RcWinScenario $h $s -Get @((New-Patched), (New-Refused))
    $r = Invoke-HpOperator -H $h -S $s -Arguments $winRun -Timeout 180
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $log = Read-HpLog $h $winName
    if ((Get-HpLogShape $log) -cne "${winHead}sync done,bootstrap done,resync failed,record done,place done placed=0,run done") { $p.Add('The log does not hold resync failed between bootstrap done and record done') }
    $rec = Get-HpRecord $h 'agentspace'
    if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add('The host is not recorded ready') }
    if (Test-Path -LiteralPath (Get-NotePath $h $winName)) { $p.Add('A run-refused note was written') }
    Write-HpProblems $name $p
  }
}

# ---- A quick start -------------------------------------------------------------------------------------------------------
if (Get-Selected 'quick-refused') {
  $name = "${pv}: a quick start whose patch check is refused in its result, through the profile, goes on: it records the host ready, leaves no note, and its warning is one quick warning reason= line of the log (plants rc1-no-profile, rc4-result-not-refused, rc14-up-fails, rc37-read-carries-role, rc42-quick-warning-unlogged)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcProvisionHome $h $s -Ready
    Set-RcSettings $h
    Set-RcProvisionScenario $h $s -Ready
    $first = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
    $p = New-HpProblems
    $hostsText = if (Test-Path -LiteralPath (Get-HpHostsFile $h)) { [IO.File]::ReadAllText((Get-HpHostsFile $h)) } else { '' }
    if ($first.TimedOut -or $first.ExitCode -ne 0) { $p.Add('The first run, a full run, did not exit 0, so the case cannot make a quick start') }
    elseif ($hostsText -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $p.Add('The first run recorded no full_run_at and fingerprint, so the case cannot make a quick start') }
    else {
      $before = @((Read-HpLog $h 'agentspace').Lines).Count
      # A host launched 2 minutes ago, so that the quick start asks its patch check.
      Set-RcProvisionScenario $h $s -Ready -Get @((New-Refused), (New-Patched)) -Launch (Get-LaunchTime 2)
      $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
      $calls = @(Get-HpCalls $s)
      Add-HpRunProblems $p $r 0
      Add-RefusalLineProblems $p (Get-HpLines $r.Stderr) $hostId 'result-role'
      Add-ProfileProblems $p $calls -Through
      $log = Read-HpLog $h 'agentspace'
      $new = @($log.Lines | Select-Object -Skip $before)
      $shape = (@($new | ForEach-Object { "$($_.Step) $($_.Outcome)" })) -join ','
      if ($shape -cne 'run begun,quick begun,quick warning,start done,record done,place done,run done') { $p.Add('The second run''s log lines are not those of a quick start with one quick warning after quick begun') }
      $want = " reason=$((Get-RefusedByRole $hostId).Substring('agentspace: '.Length))"
      if (@($new | Where-Object { $_.Step -ceq 'quick' -and $_.Outcome -ceq 'warning' -and $_.Rest -ceq $want }).Count -ne 1) { $p.Add('The quick warning line does not hold the refusal''s message as its reason') }
      $rec = Get-HpRecord $h 'agentspace'
      if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add('The host is not recorded ready') }
      if (Test-Path -LiteralPath (Get-NotePath $h)) { $p.Add('A run-refused note was written') }
      Add-MarkerProblems $p $r.Stderr 'Stderr'
    }
    Write-HpProblems $name $p
  }
}

# ---- A person's up ------------------------------------------------------------------------------------------------
$upForms = @(
  @{ Key = 'up-result'; Kind = 'result'; Role = $false; Send = $false; Say = 'in its result, without the profile'; Tag = '(plants rc6-signin-first, rc14-up-fails)' }
  @{ Key = 'up-result-role'; Kind = 'result-role'; Role = $true; Send = $false; Say = 'in its result, through the profile'; Tag = '(plants rc14-up-fails, rc37-read-carries-role)' }
  @{ Key = 'up-send'; Kind = 'send'; Role = $false; Send = $true; Say = 'at the send, without the profile'; Tag = '(plant rc14-up-fails)' }
  @{ Key = 'up-send-role'; Kind = 'send-role'; Role = $true; Send = $true; Say = 'at the send, through the profile'; Tag = '(plants rc14-up-fails, rc38-plain-retry)' }
)
foreach ($f in $upForms) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${uw}: a person's up on a host launched 2 minutes ago, whose patch check is refused $($f.Say), asks once, prints the refusal as a warning, then Ready: <id>, and exits 0 $($f.Tag)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s -Launch (Get-LaunchTime 2)
    if ($f.Role) { Set-RcSettings $h }
    if ($f.Send) { Set-RcScenario $h $s @((New-SendFailure $denied), (New-Sent)) @((New-Patched)) (Get-LaunchTime 2) }
    else { Set-RcScenario $h $s @((New-Sent)) @((New-Refused), (New-Patched)) (Get-LaunchTime 2) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('up', '-Host', 'agentspace') -Extra @{ AGENTSPACE_NESTED = '1' } -Timeout 120
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-RefusalLineProblems $p $lines $hostId $f.Kind
    if ($lines.Count -eq 0 -or $lines[-1] -cne "Ready: $hostId") { $p.Add('The last line of stderr is not Ready: <id>') }
    if (@($lines | Where-Object { $_.StartsWith('Patching', [StringComparison]::Ordinal) }).Count -ne 0) { $p.Add('A Patching message was printed') }
    if (@(Get-AwsOf $calls 'send-command').Count -ne 1) { $p.Add('There was not exactly 1 send-command') }
    Add-ProfileProblems $p $calls -Through:$f.Role
    if ($r.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
    Add-MarkerProblems $p $r.Stderr 'Stderr'
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'up-other-failure') {
  $name = "${uw}: a person's up whose send fails for another reason fails as before, with no Ready line (plant rc15-up-ignores-every-failure)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcScenario $h $s @((New-SendFailure $ordinary)) @((New-Patched)) (Get-LaunchTime 2)
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('up', '-Host', 'agentspace') -Extra @{ AGENTSPACE_NESTED = '1' } -Timeout 120
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($lines -ccontains "Ready: $hostId") { $p.Add('Ready: <id> was printed') }
    if (@($lines | Where-Object { $_ -match 'AWS refused|could not be sent' }).Count -ne 0) { $p.Add('A refusal was reported') }
    Write-HpProblems $name $p
  }
}

# ---- The ProxyCommand ------------------------------------------------------------------------------------------------
$couldNotCheck = 'agentspace: Could not check that the host has finished its updates; connecting anyway. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to see why.'
function Invoke-RcProxy($H, $S, [hashtable]$Extra = @{}) {
  $e = @{ AGENTSPACE_NESTED = '1' }
  foreach ($k in $Extra.Keys) { $e[$k] = $Extra[$k] }
  Invoke-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD' -ConformanceHome $H -Arguments @($alias) -Environment (Get-HpEnvironment -S $S -Extra $e) -TimeoutSeconds 120
}
function Add-TunnelProblems($P, $Calls) {
  if (@(Get-AwsOf $Calls 'start-session').Count -ne 1) { $P.Add('The connection was not opened: there is not exactly 1 ssm start-session') }
}
# No line of a caller's stderr names the cloud, the check, the machine or anything of AWS's.
function Add-LeakProblems($P, $Lines) {
  $rules = [ordered]@{
    'an instance ID' = '\bi-[0-9a-f]{8,17}\b'; 'a region' = '\b[a-z]{2}-[a-z]+-\d\b'; 'AWS or a service' = '\b(AWS|SSM|EC2|SendCommand|AssumeRole|AccessDenied)'
    'an operating system or patch tool' = '\b(Ubuntu|Windows|dist-upgrade|apt)\b'; 'the profile' = 'agentspace-run-command'; "the CLI's words" = 'conformance-marker'
  }
  foreach ($k in $rules.Keys) { if (@($Lines | Where-Object { $_ -cmatch $rules[$k] }).Count -gt 0) { $P.Add("Stderr names $k") } }
}
if (Get-Selected 'proxy-result') {
  $name = "${cd}: the ProxyCommand whose patch check is refused in its result connects anyway, with exit 0 and the one line that it could not check, once, and nothing of AWS's, the host's ID or the patch tool's (plants rc16-proxy-stops, rc17-proxy-leaks)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcScenario $h $s @((New-Sent)) @((New-Refused), (New-Patched)) (Get-LaunchTime 2)
    $r = Invoke-RcProxy $h $s
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-TunnelProblems $p $calls
    if (@($lines | Where-Object { $_ -ceq $couldNotCheck }).Count -ne 1) { $p.Add('The line that the updates could not be checked is not printed exactly once') }
    Add-LeakProblems $p $lines
    if ($r.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'proxy-send-role') {
  $name = "${cd}: the ProxyCommand whose send through the profile is refused connects anyway, with the one line and none of the CLI's words (plants rc16-proxy-stops, rc17-proxy-leaks, rc38-plain-retry)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcSettings $h
    Set-RcScenario $h $s @((New-SendFailure $denied), (New-Sent)) @((New-Patched)) (Get-LaunchTime 2)
    $r = Invoke-RcProxy $h $s
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-TunnelProblems $p $calls
    Add-ProfileProblems $p $calls -Through
    if (@($lines | Where-Object { $_ -ceq $couldNotCheck }).Count -ne 1) { $p.Add('The line that the updates could not be checked is not printed exactly once') }
    Add-LeakProblems $p $lines
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'proxy-half-made') {
  $name = "${cd}: the ProxyCommand whose send through a half-made profile answers that it found no credentials takes it as a refusal and no lost sign-in: it connects anyway, with the one line and none of the CLI's words (plants rc1-no-profile, rc7-send-not-refused, rc16-proxy-stops, rc17-proxy-leaks, rc38-plain-retry, rc41-half-made-is-sign-in)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcSettings $h $halfText
    Set-RcScenario $h $s @((New-SendFailure $halfWords), (New-Sent)) @((New-Patched)) (Get-LaunchTime 2)
    $r = Invoke-RcProxy $h $s
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-TunnelProblems $p $calls
    Add-ProfileProblems $p $calls -Through
    if (@($lines | Where-Object { $_ -ceq $couldNotCheck }).Count -ne 1) { $p.Add('The line that the updates could not be checked is not printed exactly once') }
    if (@($lines | Where-Object { $_ -match 'aws login|Unable to locate|sign-in has expired' }).Count -ne 0) { $p.Add('Stderr holds the CLI''s words or the lost sign-in message') }
    Add-LeakProblems $p $lines
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'proxy-diagnostic') {
  $name = "${cd}: with AGENTSPACE_DIAGNOSTIC set, the refusal's own message follows the ProxyCommand's line (plant rc18-proxy-no-detail)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcScenario $h $s @((New-Sent)) @((New-Refused), (New-Patched)) (Get-LaunchTime 2)
    $r = Invoke-RcProxy $h $s -Extra @{ AGENTSPACE_DIAGNOSTIC = '1' }
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-TunnelProblems $p $calls
    $i = [Array]::IndexOf($lines, $couldNotCheck)
    $j = -1; for ($k = 0; $k -lt $lines.Count; $k++) { if ($lines[$k].Contains("AWS refused the patch check sent to $hostId (AccessDenied).")) { $j = $k; break } }
    if ($i -lt 0) { $p.Add('The line that the updates could not be checked was not printed') }
    if ($j -lt 0) { $p.Add('The refusal''s message is not shown') }
    elseif ($j -le $i) { $p.Add('The refusal''s message does not follow the line') }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'proxy-patched') {
  $name = "${cd}: the ProxyCommand of a host whose patch check is answered prints no line about updates it could not check (plant rc19-proxy-always-warns)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-RcHome $h $s
    Set-RcScenario $h $s @((New-Sent)) @((New-Patched)) (Get-LaunchTime 2)
    $r = Invoke-RcProxy $h $s
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-TunnelProblems $p $calls
    if (@(Get-AwsOf $calls 'send-command').Count -ne 1) { $p.Add('The patch check was not asked once, so the case shows nothing') }
    if (@($lines | Where-Object { $_.Contains('Could not check that the host') }).Count -ne 0) { $p.Add('The line was printed though the check was answered') }
    Write-HpProblems $name $p
  }
}

Exit-ConformanceRun
