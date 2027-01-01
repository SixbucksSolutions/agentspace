#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the `tailscale` step of a provisioning run, by which a Windows host with a GPU joins Terry's
# Tailscale network with nobody clicking (E1.15-T02-S08, #0562; D208 S9, S11, S12; docs/operator.md, "Joining Tailscale by a
# key", "provision"; docs/conformance.md, "E1.15-T02-S08's cases and plants"), run through the test seam: what the run asks
# of the host and of Tailscale, in which order and to the byte; what it does when a lease holds the host; what each failure
# says; that Amazon DCV is checked again; which runs have no such step; and that none of the three secrets is anywhere it
# MUST NOT be.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) with the Windows host of
# `agentspace`, stores a made-up client through the operator's own `tailscale-client` where the case has one, and runs
# `provision` against the stand-ins of host-provision-common.ps1. **No case reaches Tailscale, AWS or a host**: `curl` is a
# stand-in in every run, which refuses any call it does not know, and answers from the scenario.
#
# From #0650 a full run on a host that no lease holds first sends the ahead command (D244 B5), which has the host fetch
# Tailscale and, on one that was not ready, install it. So that one Run Command names Tailscale's script; it MUST hold no
# key and no -Join, and the join stays over ssh alone. When a restart is due, the step runs before it, which the
# `restart-first` results judge; gpu-setup-common.ps1 says how the stand-in answers the ahead command.
#
# Each run gives two results: what it did, and its secrecy. **The secrecy result searches every argument and the
# environment of every program the run started, every standard input, stdout, stderr, the run's log and every file left in
# the home**, plain, as UTF-16LE, as hex and as base64. The client's secret MAY be in the first request's standard input
# alone, the access token in the second's alone, and the key in the join's alone. Two things are left out of the search of
# the files, since the check made them: the stand-ins' scenario, which holds their answers, and their records of each
# standard input, which are judged call by call.
#
# The real clock runs. `curl-slow` takes a minute or more. With the AWS stand-in, a debug build can end `viewer-broken`
# after five failed checks. A release build retries for the full five minutes, also checked on a fake clock in gpu_tests.rs.
#
# Not shown here: a lease state file that cannot be read when the step asks again, since a run that finds one fails at a
# later step too, and the limits of 120 seconds, 15 minutes and 10 minutes, which are the crate tests'
# (crates/agentspace-sync/tests/tailscale_step.rs). Nothing here shows Tailscale's own answers or a host's own script.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing, if it
# does not. **A failure's reason says what was found**, always through the suite's mask and with every made-up secret
# replaced by its name. Every instance and lease ID is made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-gpu-tailscale.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'gpu-setup-common.ps1')
. (Join-Path $PSScriptRoot 'tailscale-common.ps1')

$ErrorActionPreference = 'Stop'
$ts = 'operator.md#joining-tailscale-by-a-key'
function Get-Selected([string]$Name) { $Name -like $Case }
# Every reason below goes through this one, in place of gpu-setup-common.ps1's: the secrets are taken out before the mask.
function Format-GsText([AllowNull()][AllowEmptyString()][string]$Text) {
  $t = ((ConvertTo-HpMasked (Hide-TsSecrets $Text)) -replace '\s+', ' ').Trim()
  if ($t.Length -eq 0) { return 'nothing' }
  if ($t.Length -gt 1500) { $t.Substring(0, 1500) + '...' } else { $t }
}

# ---- The stand-ins' answers -----------------------------------------------------------------------------------------------
# Words that a host's ssh, curl and Tailscale say here, none of which MAY be shown or logged.
$sshSays = 'S08SSHSAYS'
$curlSays = 'S08CURLSAYS'
$tailscaleSays = 'S08TAILSCALESAYS'
# A host's answer: the lines of its script, each ended as PowerShell ends one, its exit code, and ssh's own stderr.
# With $Err the script's own stderr comes first there, as ssh passes it on.
function New-TjHost([string]$Out, [int]$Code = 0, [hashtable]$Write = $null, [string]$Err = '') {
  $a = @{ out = $(if ($Out) { "$Out`r`n" } else { '' }); err = $(if ($Err) { "$Err`r`n" } else { '' }) + "$sshSays made up.`n"; code = $Code }
  if ($Write) { $a['write'] = $Write }
  $a
}
# The answers of `-Address` (box/windows/agentspace-tailscale.ps1; its exit codes 0, 10 and 11): the address alone on stdout,
# ended by one LF, as a GPU host gave it on 2026-12-29; and, for a host that has not joined, nothing on stdout and the words on
# stderr. A host whose Tailscale is not installed yet, as a new one's, is 11.
function New-TjAddress([string]$Ip) { $a = New-TjHost '' 0; $a['out'] = "$Ip`n"; $a }
function New-TjNotJoined([hashtable]$Write = $null) { New-TjHost '' 11 $Write 'agentspace-tailscale: Tailscale is not installed on this host' }
# Tailscale's answer through curl: the body, a line feed and the status, as the config's write-out gives them.
function New-TjWeb([string]$Body, [int]$Status = 200, [int]$Code = 0, [hashtable]$Write = $null) {
  $a = @{ out = $(if ($Code -eq 0) { "$Body`n$Status" } else { '' }); err = "curl: $curlSays made up.`n"; code = $Code }
  if ($Write) { $a['write'] = $Write }
  $a
}
$tokenBody = '{"access_token":"' + $TsToken + '","token_type":"Bearer","expires_in":3600,"scope":"auth_keys","note":"' + $tailscaleSays + '"}'
$keyBody = '{"id":"kS08MADEUPkeyID","key":"' + $TsKey + '","description":"' + $tailscaleSays + '"}'
$refusedBody = '{"message":"' + $tailscaleSays + ' says no."}'
# The last lines of the script's -Install and -Join, word for word, with what DCV's start answered.
$dcvStarted = " DCV's start, agentspace-dcv.ps1 -Start, answered 0."
$installedLine = "Tailscale 1.106.6 is installed and its service runs.$dcvStarted"
$joinedLine = "This host is joined, as tag:agentspace-gpu.$dcvStarted"
$keyRefused = "This host was not joined: Tailscale did not take the key, or its servers may be out of reach.$dcvStarted"
# The answers of a join by a key that goes well, with those given in place of their own.
function Get-TjAnswers([hashtable]$With = @{}) {
  $a = @{
    address = @((New-TjNotJoined))
    install = @((New-TjHost "Checking the installed version.`r`n$installedLine"))
    token   = @((New-TjWeb $tokenBody))
    key     = @((New-TjWeb $keyBody))
    join    = @((New-TjHost "Starting Tailscale.`r`n$joinedLine"))
  }
  foreach ($k in $With.Keys) { $a[$k] = @($With[$k]) }
  $a
}

# ---- What the step says -------------------------------------------------------------------------------------------------
$settingUp = "Setting up Tailscale on the host of 'agentspace.windows-amd64'..."
$heldWhy = 'The host is serving other leases, so its Tailscale was left as it is.'
$noClientWhy = 'No Tailscale client is stored, so the host was not joined. To join it, run agentspace-operator desktop -Host agentspace -Join.'
$needsRestart = 'Tailscale was installed on the host, which needs a restart before it can join, so it was not joined.'
$revoked = ' The stored client may have been revoked: agentspace-operator tailscale-client stores another.'
$once = 'driver check,desktop check,viewer check'
$again = "$once,viewer check"
$installed = "installed reason=$installedLine"

# ---- What a run is judged by ----------------------------------------------------------------------------------------------
# What the step did: the exit code; what was asked of the host and of Tailscale, in order; the Run Commands of the GPU
# setup; the whole log's lines, the step's own word for word; the step's words on stderr, which are its progress line, a
# skipped line's why or a warning; that nothing ssh, curl or Tailscale said is shown; and the record.
# $Closes is the outcomes and reasons of the step's lines after `begun`. $Says is the stderr line after the progress line.
function Add-TjProblems($P, $H, $S, $Run, [string]$Asks, [string]$Gpu, [string[]]$Closes, [string]$Says = '', [switch]$Quiet, [switch]$Held) {
  Add-HpRunProblems $P $Run 0
  Add-TjAskedProblem $P $S $Asks
  Add-GsAskedProblem $P $S $Gpu
  $log = Get-GsLog $H
  $want = $fullShape.Replace('tailscale begun,tailscale installed,tailscale skipped', ((@('begun') + $Closes | ForEach-Object { "tailscale $(($_ -split ' ')[0])" }) -join ','))
  # A host that a lease holds is sent no ahead command.
  if ($Held) { $want = $want.Replace('gpu ahead,', ''); Add-GsAheadProblems $P @(Get-HpCalls $S) 'none' }
  Add-GsShapeProblem $P $log.Lines $want
  Add-TjLinesProblem $P $log.Lines $Closes
  $wantSaid = @(if (-not $Quiet) { $settingUp; if ($Says) { $Says } })
  Add-TjSaidProblem $P $Run $wantSaid
  Add-TjShownProblem $P $Run $log
  $rec = Get-GsRecord $H
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_type'] -cne 'g6.4xlarge') { $P.Add("The host is not recorded ready at g6.4xlarge. Found: $(Format-GsRecord $rec)") }
  Add-GsNoNoteProblem $P $H
}
# What the step asked, in order, and that nothing of Tailscale's went to AWS, which keeps a Run Command's text (D208 S11).
function Add-TjAskedProblem($P, $S, [string]$Want) {
  $got = @(Get-HpTailscaleAsked $S) -join ','
  if ($got -cne $Want) { $P.Add("The step asked not: $(if ($Want) { $Want } else { 'nothing' }). Found: $(Format-GsText $got)") }
  foreach ($c in @(Get-HpCalls $S)) {
    if ($c['kind'] -cne 'aws') { continue }
    $text = @($c['a']) -join "`n"
    # The ahead command names Tailscale's script, to fetch and install it, and nothing of a join.
    if ((Get-GsArgument $c '--comment') -ceq $aheadComment) {
      if ($text -cmatch '-Join|-KeyStdin' -or $text -match 'tskey') { $P.Add("Call $($c['n']), the ahead command, holds something of a Tailscale join") }
    } elseif ($text -match 'tailscale') { $P.Add("Call $($c['n']) ($(Get-HpCallName $c)) names Tailscale to AWS") }
  }
}
function Add-TjLinesProblem($P, $Lines, [string[]]$Closes) {
  $got = @($Lines | Where-Object { $_.Step -ceq 'tailscale' } | ForEach-Object { "$($_.Outcome)$($_.Rest)" }) -join ' | '
  $want = (@('begun') + $Closes) -join ' | '
  if ($got -cne $want) { $P.Add("The step's log lines are not: $(Format-GsText $want) Found: $(Format-GsText $got)") }
}
# Every line of stderr that speaks of Tailscale or curl, in order, MUST be one of the step's own.
function Add-TjSaidProblem($P, $Run, [string[]]$Want) {
  $lines = Get-HpLines $Run.Stderr
  $got = @($lines | Where-Object { $_ -match 'tailscale|curl|tskey' })
  if (($got -join "`n") -cne (@($Want) -join "`n")) { $P.Add("Stderr's lines about Tailscale are not: $(Format-GsText (@($Want) -join ' | ')) Found: $(Format-GsText ($got -join ' | '))") }
}
function Add-TjShownProblem($P, $Run, $Log) {
  $logText = (@($Log.Lines | ForEach-Object { $_.Raw }) -join "`n")
  foreach ($w in @(@($sshSays, 'ssh''s stderr'), @($curlSays, 'curl''s stderr'), @($tailscaleSays, 'an answer of Tailscale''s'))) {
    foreach ($where in @(@('stdout', $Run.Stdout), @('stderr', $Run.Stderr), @('the log', $logText))) { if ($where[1].Contains($w[0])) { $P.Add("What $($w[1]) said is in $($where[0])") } }
  }
}
# Where each secret MAY be: on one standard input each.
$mayHold = @{ token = 'client'; key = 'token'; join = 'key' }
function Add-TjSecrecyProblems($P, $H, $S, $Run) {
  $calls = @(Get-HpCalls $S)
  if ($calls.Count -eq 0) { $P.Add('No stand-in was started, so there is nothing to judge') }
  foreach ($c in $calls) {
    $who = "call $($c['n']) ($(Get-HpCallName $c)$(if ($c['tailscale']) { ", $($c['tailscale'])" }))"
    foreach ($n in @(Find-TsSecretsInText (@($c['a']) -join "`n"))) { $P.Add("The $n is in an argument of $who") }
    foreach ($n in @($c['envSecrets'])) { if ($n) { $P.Add("The $n is in the environment of $who") } }
    $may = if ($c['tailscale'] -and $mayHold.ContainsKey($c['tailscale'])) { $mayHold[$c['tailscale']] } else { '' }
    foreach ($n in @(Find-TsSecrets (Get-HpStdin $S $c['n']))) { if ($n -cne $may) { $P.Add("The $n is on the standard input of $who") } }
  }
  foreach ($n in @(Find-TsSecrets $Run.StdoutBytes)) { $P.Add("The $n is in stdout") }
  foreach ($n in @(Find-TsSecrets $Run.StderrBytes)) { $P.Add("The $n is in stderr") }
  foreach ($n in @(Find-TsSecrets (Get-GsLog $H).Bytes)) { $P.Add("The $n is in the run's log") }
  foreach ($found in @(Find-TsFiles $H.Root @('standins/scenario.json', 'standins/stdin/*'))) { $P.Add($found) }
}
$secrecyWords = 'none of the client''s secret, the access token and the key is in any argument, environment, output, log line, or file left behind, nor on any standard input but its own'
function Write-TjSecrecy([string]$What, [string]$Tag, $H, $S, $Run) {
  $p = New-HpProblems
  Add-TjSecrecyProblems $p $H $S $Run
  Write-HpProblems "${ts}: ${What}: $secrecyWords $Tag" $p
}

# ---- One run of the step ------------------------------------------------------------------------------------------------------
# Stores the made-up client through the operator, or, with a kind, one that cannot be used.
function Set-TjClient($H, $S, [string]$Kind = 'good') {
  if ($Kind -ceq 'none') { return }
  if ($Kind -ceq 'inherited') { Set-TsFileText $H ('{"version":0,"stored_at":"2026-12-26T00:00:00Z","secret_dpapi_hex":"00"}' + "`n"); return }
  $r = Invoke-TsClient $H (Get-HpEnvironment -S $S) "$TsClient`n"
  if ($r.ExitCode -ne 0 -or -not (Test-Path -LiteralPath (Get-TsFile $H) -PathType Leaf)) { throw "The made-up client was not stored: tailscale-client exited $($r.ExitCode)" }
  # Both are written over the stored file in place, so that it stays owner-only.
  if ($Kind -ceq 'bad-form') { Set-TsFileText $H "{`"version`":0}`n" }
  if ($Kind -ceq 'bad-blob') {
    $text = [IO.File]::ReadAllText((Get-TsFile $H))
    $at = $text.LastIndexOf('"}') - 1
    Set-TsFileText $H ($text.Substring(0, $at) + $(if ($text[$at] -ceq '0') { '1' } else { '0' }) + $text.Substring($at + 1))
  }
}
# The lease state file with one live `ready` lease of the host, as an answer's `write`.
function New-TjLeaseWrite($H) {
  @{ path = (Get-HpLeasesFile $H); text = ((ConvertTo-Json -InputObject ([ordered]@{ version = 0; leases = @((New-GsLease $idHolds 'ready' '')) }) -Compress -Depth 8) + "`n") }
}
# One full run and its two results. $Answers is what differs from a join that goes well, or a script block that makes it from
# the home; $Judge adds a case's own problems to the first result.
function Test-TjRun {
  param(
    [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$What, [Parameter(Mandatory)][string]$Does, [Parameter(Mandatory)][string]$Tag, [Parameter(Mandatory)][string]$SecrecyTag,
    [string]$Client = 'good', $Answers = @{}, [hashtable]$Gpu = @{}, [Parameter(Mandatory)][AllowEmptyString()][string]$Asks, [string]$Checks = $again,
    [Parameter(Mandatory)]$Closes, [string]$Says = '', [switch]$Held, [switch]$Quiet, $Extra = @{}, [int]$Timeout = 240
  )
  if (-not (Get-Selected $Id)) { return }
  $name = "${ts}: ${What}: $Does $Tag"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h
    Set-TjClient $h $s $Client
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Split-Path -Parent (Get-HpLeasesFile $h))) | Out-Null
    $with = if ($Answers -is [scriptblock]) { & $Answers $h } else { $Answers }
    $env2 = if ($Extra -is [scriptblock]) { & $Extra $h } else { $Extra }
    Set-GsScenario $h $s -Gpu $Gpu -More @{ tailscale = (Get-TjAnswers $with); secrets = $TsSecrets } -Ahead $(if ($Held) { 'none' } else { 'sent' })
    if ($Held) { Set-HpLeases $h @((New-GsLease $idHolds 'ready' '')) }
    $r = Invoke-GsProvision $h $s -Also @(if ($Quiet) { '-Quiet' }) -Extra $env2 -Timeout $Timeout
    # A closing line or a message MAY name a path of the home.
    $closes = @($Closes | ForEach-Object { $_.Replace('{HOME}', $h.Root) })
    $p = New-HpProblems
    Add-TjProblems $p $h $s $r $Asks $Checks $closes ($Says.Replace('{HOME}', $h.Root)) -Quiet:$Quiet -Held:$Held
    Write-HpProblems $name $p
    Write-TjSecrecy $What $SecrecyTag $h $s $r
  }
}
# A run whose step ends in a warning: the log's line and stderr's are the one message.
function Test-TjWarning {
  param([string]$Id, [string]$What, [string]$Tag, [string]$SecrecyTag, [string]$Client = 'good', $Answers = @{}, [string]$Asks, [string]$Checks = $again, [string[]]$Before = @(), [string]$Message, $Extra = @{}, [int]$Timeout = 240)
  Test-TjRun -Id $Id -What $What -Does 'one warning, word for word, on stderr and in the log, and the host is ready with the run''s exit 0' -Tag $Tag -SecrecyTag $SecrecyTag -Client $Client -Answers $Answers `
    -Asks $Asks -Checks $Checks -Closes (@($Before) + "warning reason=$Message") -Says "agentspace: $Message" -Extra $Extra -Timeout $Timeout
}

# ---- Joined by a key ------------------------------------------------------------------------------------------------------------
# The config a request MUST be, line by line.
function Get-TjConfig([string]$Url, [string[]]$Headers, [string]$Body) {
  $q = { param($v) '"' + $v.Replace('\', '\\').Replace('"', '\"') + '"' }
  @("url = $(& $q $Url)", 'proto = "=https"', 'connect-timeout = 10', 'max-time = 30', 'max-filesize = 65536', 'silent') + @($Headers | ForEach-Object { "header = $(& $q $_)" }) + @("data = $(& $q $Body)", 'write-out = "\n%{http_code}"')
}
$wantToken = Get-TjConfig 'https://api.tailscale.com/api/v2/oauth/token' @('Content-Type: application/x-www-form-urlencoded') "client_id=$TsClientId&client_secret=$TsClient"
$wantKey = Get-TjConfig 'https://api.tailscale.com/api/v2/tailnet/-/keys' @('Content-Type: application/json', "Authorization: Bearer $TsToken") '{"keyType":"auth","description":"agentspace-windows-amd64","expirySeconds":600,"capabilities":{"devices":{"create":{"reusable":false,"ephemeral":false,"preauthorized":true,"tags":["tag:agentspace-gpu"]}}}}'
# Problems of one request's config, compared byte for byte; the reason names the first line that differs, by its number.
function Add-TjConfigProblem($P, [AllowNull()][byte[]]$Got, [string[]]$Want, [string]$What) {
  $wanted = [Text.UTF8Encoding]::new($false).GetBytes(($Want -join "`n") + "`n")
  if ($null -eq $Got) { $P.Add("There was no request for $What"); return }
  if ([Convert]::ToBase64String($Got) -ceq [Convert]::ToBase64String($wanted)) { return }
  $lines = @([Text.Encoding]::UTF8.GetString($Got) -split "`n")
  $i = 0
  while ($i -lt $Want.Count -and $i -lt $lines.Count -and $lines[$i] -ceq $Want[$i]) { $i++ }
  $P.Add("The request for $What differs at line $($i + 1) of $($Want.Count). Found there: $(Format-GsText $(if ($i -lt $lines.Count) { $lines[$i] } else { 'no line' }))")
}
if (Get-Selected 'by-key') {
  $what = 'a GPU host that has not joined, with a client stored'
  $name = "${ts}: ${what}: the host is asked for its address, installs Tailscale, a key is made by two requests, the host joins by it, the viewer is checked again after the join, and the log's four lines come before the record (plants ts14-viewer-not-again, ts42-tailscale-by-run-command)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h
    Set-TjClient $h $s
    Set-GsScenario $h $s -More @{ tailscale = (Get-TjAnswers); secrets = $TsSecrets }
    $r = Invoke-GsProvision $h $s
    $calls = @(Get-HpCalls $s)
    $step = @($calls | Where-Object { $_['tailscale'] })
    $p = New-HpProblems
    Add-TjProblems $p $h $s $r 'address,install,token,key,join' $again @($installed, "done reason=$joinedLine")
    $sends = @(Expand-GsLooks @($calls | Where-Object { $_['kind'] -eq 'aws' -and @($_['a']) -ccontains 'agentspace provision: gpu' }))
    if ($step.Count -eq 5 -and $sends.Count -eq 4 -and ($sends[2]['n'] -gt $step[0]['n'] -or $sends[3]['n'] -lt $step[4]['n'])) { $p.Add('The viewer was not checked once before the step and once after the join') }
    Write-HpProblems $name $p

    $p = New-HpProblems
    $web = @($calls | Where-Object { $_['kind'] -ceq 'curl' })
    if ($web.Count -ne 2) { $p.Add("There were $($web.Count) runs of curl, not 2") }
    foreach ($c in $web) { if ((@($c['a']) -join ' ') -cne '-q --config -') { $p.Add('A curl was not given exactly -q --config -') } }
    Add-TjConfigProblem $p $(if ($web.Count -ge 1) { Get-HpStdin $s $web[0]['n'] }) $wantToken 'an access token'
    Add-TjConfigProblem $p $(if ($web.Count -ge 2) { Get-HpStdin $s $web[1]['n'] }) $wantKey 'a key'
    Write-HpProblems "${ts}: ${what}: the two requests are the spec's byte for byte: curl's three arguments, https alone, the limits, and a key for one device, once, for 10 minutes, with the one tag (plants ts1-secret-in-curl-args, ts10-key-reusable, ts11-no-https-only)" $p

    $p = New-HpProblems
    $hostCalls = @($step | Where-Object { $_['kind'] -ceq 'ssh' })
    $others = @($calls | Where-Object { $_['kind'] -ceq 'ssh' -and -not $_['tailscale'] } | ForEach-Object { $_['alias'] } | Sort-Object -Unique)
    $base = 'C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text -File C:/ProgramData/agentspace/agentspace-tailscale.ps1'
    $commands = @("$base -Address", "$base -Install", "$base -Join -Name agentspace-windows-amd64 -KeyStdin")
    if ($hostCalls.Count -ne 3) { $p.Add("There were $($hostCalls.Count) commands to the host in the step, not 3") }
    for ($i = 0; $i -lt [Math]::Min(3, $hostCalls.Count); $i++) {
      $c = $hostCalls[$i]; $a = @($c['a'])
      if ($a[-1] -cne $commands[$i]) { $p.Add("Command $($i + 1) is not: $($commands[$i]) Found: $(Format-GsText $a[-1])") }
      if ($others.Count -ne 1 -or $c['alias'] -cne $others[0]) { $p.Add("Command $($i + 1) does not go by the operator's alias of the host, as the set-up's does") }
      $in = [Text.Encoding]::UTF8.GetString([byte[]]@(Get-HpStdin $s $c['n']))
      if ($i -lt 2) { if ($in.Length -ne 0) { $p.Add("Command $($i + 1) was given $($in.Length) characters on its standard input, not none") } }
      elseif ($in -cne "$TsKey`n") { $p.Add("The join was not given the key as one line on its standard input, but $($in.Length) characters: $(Format-GsText $in)") }
    }
    Write-HpProblems "${ts}: ${what}: the three commands on the host are the spec's, by its operator alias, with no standard input but the join's, which is the key as one line and nothing else (plants ts12-key-in-ssh-args, ts33-client-to-host)" $p

    Write-TjSecrecy $what '(plants ts1-secret-in-curl-args, ts12-key-in-ssh-args, ts33-client-to-host, ts34-key-logged, ts40-client-in-environment)' $h $s $r
  }
}

# ---- Nothing to join --------------------------------------------------------------------------------------------------------------
# The tags of a secrecy result, by how far its run comes: no request at all, the first one, or the join.
$keyless = '(no plant: a sound run makes no request here, so it has no secret to lose)'
$first = '(plant ts1-secret-in-curl-args)'
$all = '(plants ts1-secret-in-curl-args, ts12-key-in-ssh-args, ts33-client-to-host, ts34-key-logged)'
Test-TjRun -Id 'joined' -What 'a GPU host that has joined already' -Does 'it is asked to install Tailscale all the same, no key is asked for, no join is made, and the viewer is checked again' `
  -Tag '(plants ts6-joined-skips-install, ts7-joined-joins-again, ts14-viewer-not-again, ts41-real-viewer-not-checked, ts42-tailscale-by-run-command)' -SecrecyTag $keyless -Answers @{ address = (New-TjAddress '100.64.0.7') } `
  -Asks 'address,install' -Closes @($installed, 'done reason=The host had joined already.')
Test-TjRun -Id 'no-client' -What 'a GPU host that has not joined, with no client stored' -Does 'Tailscale is installed, no key is asked for, the log and stderr say how to join it, and the viewer is checked again' `
  -Tag '(plant ts14-viewer-not-again)' -SecrecyTag $keyless -Client 'none' -Asks 'address,install' -Closes @($installed, "skipped reason=$noClientWhy") -Says $noClientWhy
Test-TjRun -Id 'quiet' -What 'a join by a key with -Quiet' -Does 'the step does and logs the same, and stderr says nothing of Tailscale' `
  -Tag '(plant ts39-quiet-prints-step)' -SecrecyTag $all -Quiet -Asks 'address,install,token,key,join' -Closes @($installed, "done reason=$joinedLine")

# ---- A host that serves a lease ------------------------------------------------------------------------------------------------------
Test-TjRun -Id 'held-start' -What 'a GPU host that a live ready lease holds when the step begins' -Does 'nothing is asked of it or of Tailscale, and the viewer is not checked again' `
  -Tag '(plant ts2-held-start-not-asked)' -SecrecyTag $keyless -Held -Asks '' -Checks $once -Closes @("skipped reason=$heldWhy") -Says $heldWhy
Test-TjRun -Id 'held-install' -What 'a lease that becomes ready while the host is asked for its address' -Does 'Tailscale is not installed, no key is asked for, and the viewer is not checked again' `
  -Tag '(plant ts3-held-install-not-asked)' -SecrecyTag $keyless -Answers { param($h) @{ address = (New-TjNotJoined (New-TjLeaseWrite $h)) } } `
  -Asks 'address' -Checks $once -Closes @("skipped reason=$heldWhy") -Says $heldWhy
Test-TjRun -Id 'held-key' -What 'a lease that becomes ready while Tailscale is installed' -Does 'no key is asked for, and the viewer is checked again after the install' `
  -Tag '(plant ts4-held-key-not-asked)' -SecrecyTag $keyless -Answers { param($h) @{ install = (New-TjHost $installedLine 0 (New-TjLeaseWrite $h)) } } `
  -Asks 'address,install' -Closes @($installed, "skipped reason=$heldWhy") -Says $heldWhy
Test-TjRun -Id 'held-join' -What 'a lease that becomes ready while a key is made' -Does 'the host is not asked to join, and the viewer is checked again after the install' `
  -Tag '(plant ts5-held-join-not-asked)' -SecrecyTag '(plants ts1-secret-in-curl-args, ts34-key-logged)' -Answers { param($h) @{ key = (New-TjWeb $keyBody 200 0 (New-TjLeaseWrite $h)) } } `
  -Asks 'address,install,token,key' -Closes @($installed, "skipped reason=$heldWhy") -Says $heldWhy

# ---- The address and the install fail ------------------------------------------------------------------------------------------------
$noAddress = 'The host could not be asked about Tailscale: '
Test-TjWarning -Id 'address-lost' -What 'a host whose address question loses its connection' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag $keyless -Answers @{ address = (New-TjHost '' 255) } `
  -Asks 'address' -Checks $once -Message "${noAddress}the connection failed."
Test-TjWarning -Id 'address-bad' -What 'a host that answers an address outside 100.64.0.0/10' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag $keyless -Answers @{ address = (New-TjAddress '192.0.2.7') } `
  -Asks 'address' -Checks $once -Message "${noAddress}its answer could not be read."
Test-TjWarning -Id 'address-one' -What 'a host whose address question ends with 1' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag $keyless -Answers @{ address = (New-TjHost '' 1 $null 'agentspace-tailscale: without its test seam it runs only as SYSTEM or agent; nothing was done') } `
  -Asks 'address' -Checks $once -Message "${noAddress}its script ended with 1."
$noInstall = 'Tailscale was not set up on the host: '
Test-TjWarning -Id 'install-one' -What 'an install that ends with 1' -Tag '(plants ts8-failure-fails-run, ts14-viewer-not-again)' -SecrecyTag $keyless `
  -Answers @{ install = (New-TjHost "Installing.`r`nThe installer$([char]1)failed`tat its end." 1) } `
  -Asks 'address,install' -Message "${noInstall}The installer?failed?at its end."
Test-TjWarning -Id 'install-silent' -What 'an install that prints nothing and ends with 5' -Tag '(plants ts8-failure-fails-run, ts14-viewer-not-again)' -SecrecyTag $keyless -Answers @{ install = (New-TjHost '' 5) } `
  -Asks 'address,install' -Message "${noInstall}its script ended with 5."
Test-TjWarning -Id 'install-lost' -What 'an install whose answer is lost with the connection' -Tag '(plants ts8-failure-fails-run, ts14-viewer-not-again, ts30-lost-install-no-viewer)' -SecrecyTag $keyless `
  -Answers @{ install = (New-TjHost 'Installing.' 255) } -Asks 'address,install' -Message "${noInstall}the connection failed."
foreach ($code in 3010, 194) {
  Test-TjWarning -Id "install-$code" -What "an install that ends with $code, which asks for a restart" -Tag '(plants ts8-failure-fails-run, ts9-restart-code-joins, ts14-viewer-not-again)' -SecrecyTag $keyless `
    -Answers @{ install = (New-TjHost "Tailscale 1.106.6 was installed, and a restart is needed before it can be used.$dcvStarted" $code) } -Asks 'address,install' -Message $needsRestart
}

# ---- A stored client that cannot be used -----------------------------------------------------------------------------------------------
$badClient = 'The stored Tailscale client could not be used, so the host was not joined: '
Test-TjWarning -Id 'client-rules' -What 'a stored client whose file is not owner-only' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag $keyless -Client 'inherited' -Asks 'address,install' -Before @($installed) `
  -Message "${badClient}The Tailscale client's file is not owner-only, so it was not used."
Test-TjWarning -Id 'client-form' -What 'a stored client whose file is not in agentspace''s form' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag $keyless -Client 'bad-form' -Asks 'address,install' -Before @($installed) `
  -Message "${badClient}The Tailscale client's secret or its file is not in agentspace's form."
Test-TjWarning -Id 'client-blob' -What 'a stored client whose blob was changed' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag $keyless -Client 'bad-blob' -Asks 'address,install' -Before @($installed) `
  -Message "${badClient}The Tailscale client could not be decrypted for this Windows user."

# ---- The two requests fail -------------------------------------------------------------------------------------------------------------
$noKey = 'Tailscale gave no key for the host, so it was not joined: '
foreach ($status in 400, 401, 403) {
  Test-TjWarning -Id "token-$status" -What "an access token refused with HTTP $status" -Tag '(plants ts8-failure-fails-run, ts13-answer-shown, ts28-status-not-read)' -SecrecyTag $first `
    -Answers @{ token = (New-TjWeb $refusedBody $status) } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}it answered HTTP $status when asked for an access token.$revoked"
}
Test-TjWarning -Id 'token-500' -What 'an access token refused with HTTP 500, which is no word on the client' -Tag '(plants ts8-failure-fails-run, ts13-answer-shown, ts28-status-not-read)' -SecrecyTag $first `
  -Answers @{ token = (New-TjWeb $refusedBody 500) } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}it answered HTTP 500 when asked for an access token."
foreach ($status in 400, 401, 403) {
  Test-TjWarning -Id "key-$status" -What "a key refused with HTTP $status, which says what the client and the tailnet need" -Tag '(plants ts8-failure-fails-run, ts13-answer-shown, ts28-status-not-read)' -SecrecyTag $first `
    -Answers @{ key = (New-TjWeb $refusedBody $status) } -Asks 'address,install,token,key' -Before @($installed) `
    -Message "${noKey}it answered HTTP $status when asked for a key. The stored client needs Write for Auth Keys and the tag tag:agentspace-gpu, which must be in the tailnet's policy."
}
Test-TjWarning -Id 'token-not-json' -What 'an answer for an access token that is not JSON' -Tag '(plants ts8-failure-fails-run, ts13-answer-shown)' -SecrecyTag $first `
  -Answers @{ token = (New-TjWeb "<html>$tailscaleSays</html>") } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}its answer could not be read when asked for an access token."
Test-TjWarning -Id 'token-bad-form' -What 'an access token that holds a quote and a line end, and so another line of config' -Tag '(plants ts8-failure-fails-run, ts38-token-form-not-checked)' -SecrecyTag $first `
  -Answers @{ token = (New-TjWeb ('{"access_token":"' + $TsToken + '\"\nurl = \"https://example.com/"}')) } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}its answer could not be read when asked for an access token."
Test-TjWarning -Id 'key-bad-form' -What 'a key that holds a line end' -Tag '(plants ts8-failure-fails-run, ts29-key-form-not-checked)' -SecrecyTag $first `
  -Answers @{ key = (New-TjWeb ('{"key":"' + $TsKey + '\nmore"}')) } -Asks 'address,install,token,key' -Before @($installed) -Message "${noKey}its answer could not be read when asked for a key."
Test-TjWarning -Id 'curl-28' -What 'a curl that gets no answer in time for an access token' -Tag '(plants ts8-failure-fails-run, ts13-answer-shown)' -SecrecyTag $first `
  -Answers @{ token = (New-TjWeb '' 0 28) } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}curl ended with 28 when asked for an access token (no answer in time)."
Test-TjWarning -Id 'curl-6' -What 'a curl that does not find the server''s name for a key' -Tag '(plants ts8-failure-fails-run, ts13-answer-shown)' -SecrecyTag $first `
  -Answers @{ key = (New-TjWeb '' 0 6) } -Asks 'address,install,token,key' -Before @($installed) -Message "${noKey}curl ended with 6 when asked for a key (the server's name was not found)."
Test-TjWarning -Id 'curl-56' -What 'a curl that ends with a code that has no words of its own' -Tag '(plants ts8-failure-fails-run, ts13-answer-shown)' -SecrecyTag $first `
  -Answers @{ token = (New-TjWeb '' 0 56) } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}curl ended with 56 when asked for an access token."
Test-TjWarning -Id 'curl-missing' -What 'a curl that is not there' -Tag '(plant ts8-failure-fails-run)' -SecrecyTag '(no plant: no curl and no join is started, so nothing is given a secret)' `
  -Extra { param($h) @{ AGENTSPACE_CURL_CMD = (Join-Path $h.Root 'nowhere\curl.exe') } } -Asks 'address,install' -Before @($installed) -Message "${noKey}AGENTSPACE_CURL_CMD names {HOME}\nowhere\curl.exe, which cannot be run."
Test-TjWarning -Id 'curl-slow' -What 'a curl that has not ended after 40 seconds' -Tag '(plants ts8-failure-fails-run, ts31-no-curl-limit)' -SecrecyTag $first `
  -Answers @{ token = ((New-TjWeb $tokenBody) + @{ seconds = 60 }) } -Asks 'address,install,token' -Before @($installed) -Message "${noKey}no answer came within 40 seconds when asked for an access token." -Timeout 360

# ---- The join fails ---------------------------------------------------------------------------------------------------------------------
$noJoin = 'The host did not join Tailscale: '
Test-TjWarning -Id 'join-one' -What 'a join that ends with 1' -Tag '(plants ts8-failure-fails-run, ts14-viewer-not-again)' -SecrecyTag $all `
  -Answers @{ join = (New-TjHost "Joining.`r`n$keyRefused" 1) } -Asks 'address,install,token,key,join' -Before @($installed) -Message "${noJoin}$keyRefused"
Test-TjWarning -Id 'join-lost' -What 'a join whose connection is lost' -Tag '(plants ts8-failure-fails-run, ts14-viewer-not-again)' -SecrecyTag $all `
  -Answers @{ join = (New-TjHost 'Joining.' 255) } -Asks 'address,install,token,key,join' -Before @($installed) -Message "${noJoin}the connection failed."
$hidden = "${noJoin}its script ended with 1, and what it said is not shown."
$allShown = $all.Replace('(plants ', '(plants ts27-host-line-shown, ')
Test-TjWarning -Id 'join-says-key' -What 'a join whose last line holds the whole key' -Tag '(plants ts8-failure-fails-run, ts27-host-line-shown)' -SecrecyTag $allShown `
  -Answers @{ join = (New-TjHost "The key $TsKey was refused." 1) } -Asks 'address,install,token,key,join' -Before @($installed) -Message $hidden
Test-TjWarning -Id 'join-says-part' -What 'a join whose last line holds eight characters in a row of the key' -Tag '(plants ts8-failure-fails-run, ts27-host-line-shown)' -SecrecyTag $all `
  -Answers @{ join = (New-TjHost "The key with $($TsKeyMark2.Substring(4, 8)) in it was refused." 1) } -Asks 'address,install,token,key,join' -Before @($installed) -Message $hidden
Test-TjWarning -Id 'join-says-link' -What 'a join whose last line holds a link' -Tag '(plants ts8-failure-fails-run, ts27-host-line-shown)' -SecrecyTag $all `
  -Answers @{ join = (New-TjHost 'To join, open https://login.tailscale.com/a/s08madeup' 1) } -Asks 'address,install,token,key,join' -Before @($installed) -Message $hidden

# ---- Amazon DCV after it ------------------------------------------------------------------------------------------------------------------
$works = New-GsSaid 0 $gsWorks.viewer
$broken = New-GsSaid 10 $gsViewerDown
Test-TjRun -Id 'viewer-late' -What 'a viewer that does not work at once after a join' -Does 'it is checked again until it works, and the run goes on and records the host ready' `
  -Tag '(plants ts14-viewer-not-again, ts41-real-viewer-not-checked)' -SecrecyTag $all -Gpu @{ 'viewer check' = @($works, $broken, $works) } -Asks 'address,install,token,key,join' -Checks "$once,viewer check,viewer check" -Closes @($installed, "done reason=$joinedLine")

# A run that the check after the step ends: the step's lines are all there, `gpu failed` comes after them and last, the
# record is failed, and the note says so.
function Test-TjViewerFails {
  param([string]$Id, [string]$What, [string]$Tag, [string]$SecrecyTag, [hashtable]$Gpu, [string]$Message, [string]$Sentence, [int]$Checks, [int]$Timeout)
  if (-not (Get-Selected $Id)) { return }
  $name = "${ts}: ${What}: the run fails as the GPU setup's, exit 1, with gpu failed as the log's last line after the step's own, nothing placed, the record failed and the note's sentence for it $Tag"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h -State 'failed'
    Set-TjClient $h $s
    Set-GsScenario $h $s -Gpu $Gpu -More @{ tailscale = (Get-TjAnswers); secrets = $TsSecrets }
    $extra = @{}
    if ($Id -eq 'viewer-broken') { $extra.AGENTSPACE_VIEWER_TEST_FIVE = '1' }
    $r = Invoke-GsProvision $h $s -Extra $extra -Timeout $Timeout
    $log = Get-GsLog $h
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-TjAskedProblem $p $s 'address,install,token,key,join'
    Add-GsShapeProblem $p $log.Lines 'run begun,deploy done,start done,gpu ahead,setup begun,setup done,gpu begun,gpu ahead,gpu done,tailscale begun,tailscale installed,tailscale done,gpu failed'
    Add-TjLinesProblem $p $log.Lines @($installed, "done reason=$joinedLine")
    Add-TjShownProblem $p $r $log
    $asked = @(Get-HpGpuAsked $s)
    if ((@($asked | Select-Object -First 3) -join ',') -cne $once -or @($asked | Select-Object -Skip 3 | Where-Object { $_ -cne 'viewer check' }).Count -ne 0 -or $asked.Count -lt 3 + $Checks) { $p.Add("The GPU sends are not the three checks and then the viewer's alone, at least $Checks of them. Found: $(Format-GsText ($asked -join ','))") }
    if ($Message) {
      Add-GsStderrProblem $p $r $Message
      Add-GsRestProblem $p $log.Lines 'gpu' 'failed' " reason=$($Message.Substring('agentspace: '.Length))"
    }
    $rec = Get-GsRecord $h
    if ($null -eq $rec -or $rec['state'] -cne 'failed' -or $rec.ContainsKey('last_success_at') -or $rec.ContainsKey('fingerprint')) { $p.Add("The record is not that of a failed run. Found: $(Format-GsRecord $rec)") }
    $note = Get-GsNotePath $h
    $text = if (Test-Path -LiteralPath $note -PathType Leaf) { [IO.File]::ReadAllText($note) } else { '' }
    if ($text -cnotmatch ('^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + [regex]::Escape($Sentence) + "`n\z")) { $p.Add("The run's note is not the time, a space and '$Sentence'. Found: $(Format-GsText $text)") }
    Write-HpProblems $name $p
    Write-TjSecrecy $What $SecrecyTag $h $s $r
  }
}
Test-TjViewerFails -Id 'viewer-refused' -What 'a viewer''s check that AWS refuses after a join' -Tag '(plants ts14-viewer-not-again, ts15-viewer-only-warns, ts41-real-viewer-not-checked)' -SecrecyTag $all `
  -Gpu @{ 'viewer check' = @($works, @{ status = 'Failed'; details = 'AccessDenied'; out = '' }) } -Message '' -Sentence 'AWS refused a command that sets this host up.' -Checks 1 -Timeout 240
Test-TjViewerFails -Id 'viewer-broken' -What 'a viewer that still does not work after repeated checks following a join' -Tag '(plants ts14-viewer-not-again, ts15-viewer-only-warns, ts41-real-viewer-not-checked)' -SecrecyTag $all `
  -Gpu @{ 'viewer check' = @($works, $broken) } -Message "agentspace: The GPU setup of $hostId failed at its viewer: it still does not work after Tailscale was set up: $gsViewerDown" `
  -Sentence "This host's setup failed: gpu." -Checks 5 -Timeout 900

# ---- A restart is due ------------------------------------------------------------------------------------------------------------
# One part is missing, its install asks for a restart and the new boot answers at once. The step's work is then done
# between the last install and the restart, once, and the viewer's check of its own is not made, since the checks after
# the restart cover it (D244 B5).
$restartGpu = @{
  'desktop check'   = @((New-GsSaid 10 $gsNoSignIn), (New-GsSaid 0 $gsWorks.desktop))
  'desktop install' = @((New-GsSaid 3010 $gsDesktopRestart))
}
# A run of such a host. $Answers is a script block that gives what differs from a join that goes well; $Judge adds the
# case's own problems.
function Test-TjRestart {
  param([string]$Id, [string]$What, [string]$Does, [string]$Tag, [scriptblock]$Answers, [scriptblock]$Judge)
  if (-not (Get-Selected $Id)) { return }
  $name = "${ts}: ${What}: $Does $Tag"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h
    Set-TjClient $h $s
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Split-Path -Parent (Get-HpLeasesFile $h))) | Out-Null
    Set-GsScenario $h $s -Gpu $restartGpu -More @{ tailscale = (Get-TjAnswers (& $Answers $h)); secrets = $TsSecrets }
    $r = Invoke-GsProvision $h $s -Timeout 240
    $p = New-HpProblems
    Add-TjAskedProblem $p $s 'address,install,token,key,join'
    & $Judge $p $h $s $r
    Write-HpProblems $name $p
    Write-TjSecrecy $What $all $h $s $r
  }
}
# The problems of a run whose restart is made: the GPU sends, one restart, the step's work before the mark, the log's
# lines in their order and the record.
function Add-TjRestartedProblems($P, $H, $S, $Run, [string[]]$Closes) {
  Add-HpRunProblems $P $Run 0
  Add-GsAskedProblem $P $S "$once,desktop install,mark,restart,boot,$once"
  $calls = @(Get-HpCalls $S)
  $sends = @(Expand-GsLooks @($calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-GsArgument $_ '--comment') -ceq 'agentspace provision: gpu' }))
  $step = @($calls | Where-Object { $_['tailscale'] })
  if ($sends.Count -ge 6 -and @($step | Where-Object { $_['n'] -lt $sends[3]['n'] -or $_['n'] -gt $sends[4]['n'] }).Count -ne 0) { $P.Add('The step''s work was not all between the install and the mark of the restart') }
  $lines = (@('begun') + $Closes | ForEach-Object { "tailscale $(($_ -split ' ')[0])" }) -join ','
  $log = Get-GsLog $H
  Add-GsShapeProblem $P $log.Lines ($fullShape.Replace('gpu done,tailscale begun,tailscale installed,tailscale skipped', "gpu installing,gpu installed,$lines,gpu restarting,gpu restarted,gpu done"))
  Add-TjLinesProblem $P $log.Lines $Closes
  Add-TjShownProblem $P $Run $log
  $rec = Get-GsRecord $H
  if ($null -eq $rec -or $rec['state'] -cne 'ready') { $P.Add("The host is not recorded ready. Found: $(Format-GsRecord $rec)") }
  Add-GsNoNoteProblem $P $H
}
Test-TjRestart -Id 'restart-first' -What 'a join by a key on a host whose setup needs a restart' -Does 'Tailscale is set up and joined once, before the restart, the viewer is not checked for the step, and the host restarts once and is ready' `
  -Tag '(plants ts43-no-step-before-restart, ts44-step-twice, ts45-viewer-checked-before-restart)' -Answers { param($h) @{} } `
  -Judge { param($p, $h, $s, $r) Add-TjRestartedProblems $p $h $s $r @($installed, "done reason=$joinedLine") }
Test-TjRestart -Id 'restart-first-fails' -What 'a join that fails before a restart that is due' -Does 'it is one warning, the restart is made all the same, and the step is not made again after it' `
  -Tag '(plants ts43-no-step-before-restart, ts44-step-twice)' -Answers { param($h) @{ join = (New-TjHost "Joining.`r`n$keyRefused" 1) } } `
  -Judge { param($p, $h, $s, $r) Add-TjRestartedProblems $p $h $s $r @($installed, "warning reason=${noJoin}$keyRefused") }
Test-TjRestart -Id 'restart-first-held' -What 'a lease that becomes ready while the host joins, before a restart that is due' -Does 'the leases are read after the step, so the host is neither marked nor restarted and the run says to release the other leases first' `
  -Tag '(plants gs16-held-restart-not-asked, ts43-no-step-before-restart, ts46-leases-read-before-step)' -Answers { param($h) @{ join = (New-TjHost $joinedLine 0 (New-TjLeaseWrite $h)) } } `
  -Judge {
    param($p, $h, $s, $r)
    Add-HpRunProblems $p $r 1
    Add-GsAskedProblem $p $s "$once,desktop install"
    Add-GsStderrProblem $p $r "agentspace: The GPU setup of $hostId failed at its restart: the host is serving other leases, so it is not restarted. Release them first. What was installed needs a restart."
  }

# ---- Runs with no such step ------------------------------------------------------------------------------------------------------------------
# A run that MUST ask nothing: no call of curl, none of the three commands, no line in its log and no word on stderr.
function Add-TjNothingProblems($P, $S, $Run, $Lines) {
  Add-HpRunProblems $P $Run 0
  Add-TjAskedProblem $P $S ''
  $n = @(Get-HpCalls $S | Where-Object { $_['kind'] -ceq 'curl' }).Count
  if ($n -ne 0) { $P.Add("curl was started $n times") }
  if (@($Lines | Where-Object { $_.Step -ceq 'tailscale' }).Count -ne 0) { $P.Add("The log has lines of the step. Found: $(Format-GsLog $Lines)") }
  if (@($Lines | Where-Object { $_.Step -ceq 'run' -and $_.Outcome -ceq 'done' -and $_.Rest -ceq '' }).Count -ne 1) { $P.Add("The log does not end a run that is done. Found: $(Format-GsLog $Lines)") }
  Add-TjSaidProblem $P $Run @()
}
if (Get-Selected 'quick') {
  $what = 'a quick start of a GPU host, with a client stored'
  $name = "${ts}: ${what}: no call of curl, none of the three commands on the host, and no line of the step (plant ts17-quick-start-too)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    if (Invoke-GsFullRun $p $h $s) {
      Set-TjClient $h $s
      $before = @((Get-GsLog $h).Lines).Count
      Set-GsScenario $h $s -More @{ tailscale = (Get-TjAnswers); secrets = $TsSecrets } -Ahead 'none'
      $r = Invoke-GsProvision $h $s
      $new = @((Get-GsLog $h).Lines | Select-Object -Skip $before)
      if (@($new | Where-Object { $_.Step -ceq 'quick' -and $_.Outcome -ceq 'begun' }).Count -ne 1) { $p.Add("The second run was not a quick start. Found: $(Format-GsLog $new)") }
      Add-TjNothingProblems $p $s $r $new
      Write-TjSecrecy $what $keyless $h $s $r
    }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'plain-windows') {
  $what = 'a full run of a Windows host of a type with no GPU, with a client stored'
  $name = "${ts}: ${what}: no call of curl, none of the three commands on the host, and no line of the step (plant ts16-every-host)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    Initialize-GsHome $h -Type 'm8a.4xlarge'
    Set-TjClient $h $s
    Set-GsScenario $h $s -Type 'm8a.4xlarge' -More @{ tailscale = (Get-TjAnswers); secrets = $TsSecrets } -Ahead 'none'
    $r = Invoke-GsProvision $h $s
    Add-TjNothingProblems $p $s $r (Get-GsLog $h).Lines
    Write-HpProblems $name $p
    Write-TjSecrecy $what $keyless $h $s $r
  }
}
if (Get-Selected 'linux') {
  $what = 'a full run of a linux/arm64 host, with a client stored'
  $name = "${ts}: ${what}: no call of curl, no ssh that names the Tailscale script, and no line of the step (plant ts16-every-host)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $hostId)))
    Set-TjClient $h $s
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists); tailscale = (Get-TjAnswers); secrets = $TsSecrets }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    Add-TjNothingProblems $p $s $r (Read-HpLog $h 'agentspace').Lines
    Write-HpProblems $name $p
    Write-TjSecrecy $what $keyless $h $s $r
  }
}

Exit-ConformanceRun
