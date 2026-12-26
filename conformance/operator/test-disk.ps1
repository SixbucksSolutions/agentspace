#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `disk` command and of `retire`'s refusal of a host that still has a disk
# (docs/operator.md, "disk" and "retire"; D206 E2 to E5; docs/conformance.md, "E1.15-T01-S03's cases"), and of
# what `disk` does for a Linux host (D209 X3 to X15; "E1.15-T02-S09's cases").
# Cards #0546 (E1.15-T01-S03) and #0567 (E1.15-T02-S09). The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it
# takes its default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# What it does: it runs the operator in a throwaway home (the harness's) with a stand-in `aws` that holds the
# host's volumes in a file beside it and records every call, and a stand-in `ssh` that records its arguments.
# It judges the exit code, stdout, stderr, the AWS calls in order, what the ssh was asked to run, and the order
# of the calls of both. Every ID in it is made up, in AWS's shapes, built from two pieces. A reason names what
# differs and counts; it never quotes a program's output, a path or an ID.
#
# The command line's refusals, a command stopped after each step and the calls of each form are the operator
# crate's own tests (crates/agentspace-operator/tests/disk.rs), which run on every system. The cases here are
# the few that only the built program on Windows shows: it signs with a certificate authority made on Windows
# and starts the Windows stand-ins of ssh and aws through cmd.exe, with `=`, `,` and `[{...}]` in arguments.
#
# Cases (the IDs are this file's own, in each result's name):
#   DK1  The list: one line for each disk in the order of the letters, on stderr, after one read; with none,
#        `Disks     none`.
#   DK2  -Add from nothing: the six AWS calls in order, the tags and the volume's kind among them, then one ssh
#        that runs agentspace-disk.ps1 -SetUp with the volume, the letter and the size.
#   DK3  -Add whose host step fails exits 1 with operator.md's line, and the same command again makes and
#        attaches nothing and runs the host's step.
#   DK4  -Grow changes the volume to the total, and runs the host's step with the total.
#   DK5  -Remove from a running host: the host's release before the detach, the delete last (a); a release that
#        fails leaves the volume attached, with neither a detach nor a delete (b).
#   DK6  Refusals with no AWS call: a letter, a -Confirm that is not the disk's name, -Add with no -GiB, no
#        -Platform, a Linux disk past 512 GiB, -DiscardWork without -Remove, and -DiscardWork for a
#        windows/amd64 host.
#   DK7  retire of a host with a disk is refused, naming it, after one AWS call, and the registry is unchanged
#        (a); so is a retire whose read of the disks fails, with the read's own text (b); and a retire of a
#        linux/arm64 host with a disk is refused as a Windows host's is (c).
#   DK8  -Add to a linux/arm64 host from nothing: the reads filter on its platform, the disk is attached at
#        /dev/sdf, and one ssh runs agentspace-disk set-up with the volume, the letter and the size.
#   DK9  -Remove from a running linux/arm64 host whose release fails makes neither a detach nor a delete.
#   DK10 -Remove from a running linux/arm64 host whose detach fails after the release ends with the line that
#        says how to finish it.
#   DK11 -Remove from a stopped linux/arm64 host is refused after its two reads, and with -DiscardWork
#        detaches and deletes with no ssh.
#
# Each case's tag is in the form scripts\plant-verdict.ps1 reads, `(no plant: <why>)`, or names its plant
# (conformance/operator/plants).
#
# WHAT WAS SHOWN, AND HOW. This file runs on Windows alone: the harness ends a run elsewhere with its one
# SKIPPED line. Its judgments were shown on the EC2 host, on linux/arm64, in a scratch driver that stands in
# for the harness's functions (a throwaway home, the process runner, the result line, a shell file for each
# .cmd) and runs this file's own two stand-in scripts as written:
# 1. Against the Rust operator built from e24ac2fb: DK1, DK6, DK7a and DK7b passed. DK2 to DK5 sign for the host,
#    which only Windows can do, so they were not run against it.
# 2. Against a scratch fake of the operator, a small pwsh program that makes the calls docs/operator.md gives:
#    all nine results passed. Then each of these loosened fakes failed the results named and no others:
#    one whose -Add makes a volume when the letter has one (DK3), one whose -Grow gives the host the old size
#    (DK4), one that detaches and deletes after a failed release (DK5b), and one that asks for no release
#    (DK5a, DK5b).
# 3. Against the Rust operator built with the plant dk4-read-passes: DK7b failed and the others ran as before.
# Not shown that way, and why: DK2 to DK5 against the Rust operator, the Windows `.cmd` wrappers and the quoting
# of an argument through cmd.exe, and the harness's own functions.
#
# DK6's new lines, DK7c and DK8 to DK11 are #0567's. DK8 to DK10 sign for the host, so only Windows runs them;
# docs/conformance.md, "E1.15-T02-S09's cases", says what was shown of the others and how.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-disk.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#disk'
$noPlant = '(no plant: none made for this case)'
$deadlineSeconds = 180

# ---- The made-up data ----

$project = 'xpired'
$hostName = 'xpired.windows-amd64'
$stack = 'agentspace-windows-amd64-host-xpired'
$instance = 'i' + '-' + '0d1d1d1d1d1d1d1d1'
$volD = 'vol' + '-' + '0d0d0d0d0d0d0d0d0'
$volE = 'vol' + '-' + '0e0e0e0e0e0e0e0e0'
$zone = 'us-east-2a'
$alias = "agentspace-host.$hostName"
$hostLine = 'D: 200.0 GiB, 199.9 GiB free'
# The project's linux/arm64 host, whose name is the project's own (D209).
$linuxStack = 'agentspace-host-xpired'
$linuxAlias = "agentspace-host.$project"
$linuxHostLine = '/data/d: 196.7 GiB, 186.6 GiB free'

# The stand-in `aws`: one pwsh script, started by the .cmd of New-OperatorStandIn. That .cmd appends one plain
# line to `aws-calls.log` beside it, so this script MUST NOT share that file: it logs each call to
# `aws-standin-calls.log` as one line holding the JSON array of its arguments, and its operation to
# `order.log`, which the stand-in ssh writes too. It keeps the volumes in `disk-state.json` and changes them as
# each call would, at once, so a wait's first read finds what it waits for. It never reads stdin and starts no
# program.
$awsStandInScript = @'
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$argv = [string[]]$args
[IO.File]::AppendAllText((Join-Path $dir 'aws-standin-calls.log'), ((ConvertTo-Json -InputObject $argv -Compress) + "`n"))
[IO.File]::AppendAllText((Join-Path $dir 'order.log'), ("aws " + $argv[1] + "`n"))
$stateFile = Join-Path $dir 'disk-state.json'
$state = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($stateFile)) -AsHashtable
function Get-Option([string]$Name) {
  $i = [Array]::IndexOf($argv, $Name)
  if ($i -ge 0 -and ($i + 1) -lt $argv.Count) { return [string]$argv[$i + 1] }
  return ''
}
function Get-Volume { $id = Get-Option '--volume-id'; return @($state.volumes | Where-Object { $_.id -ceq $id })[0] }
function ConvertTo-VolumeDoc($v) {
  $attachments = @()
  if ($v.instance) { $attachments = @([ordered]@{ VolumeId = $v.id; InstanceId = $v.instance; State = 'attached' }) }
  $tags = @(
    [ordered]@{ Key = 'Name'; Value = "$($state.host)-$($v.letter)" },
    [ordered]@{ Key = 'agentspace-project'; Value = $state.project },
    [ordered]@{ Key = 'agentspace-platform'; Value = $state.platform },
    [ordered]@{ Key = 'agentspace-letter'; Value = $v.letter })
  return [ordered]@{ VolumeId = $v.id; Size = $v.size; State = $(if ($v.instance) { 'in-use' } else { 'available' }); AvailabilityZone = $state.zone; Attachments = $attachments; Tags = $tags }
}
$out = $null
$code = 0
if ($argv[1] -ceq 'describe-volumes' -and (Test-Path -LiteralPath (Join-Path $dir 'aws.fail'))) {
  [Console]::Error.Write('An error occurred (UnauthorizedOperation) when calling the DescribeVolumes operation: You are not authorized')
  exit 254
}
if ($argv[1] -ceq 'detach-volume' -and (Test-Path -LiteralPath (Join-Path $dir 'detach.fail'))) {
  [Console]::Error.Write('An error occurred (IncorrectState) when calling the DetachVolume operation: planted')
  exit 254
}
switch ($argv[1]) {
  'describe-instances' {
    $out = [ordered]@{ Reservations = @([ordered]@{ Instances = @([ordered]@{ InstanceId = (Get-Option '--instance-ids'); State = [ordered]@{ Name = $state.running }; Placement = [ordered]@{ AvailabilityZone = $state.zone }; InstanceType = 'g6.4xlarge' }) }) }
  }
  'describe-volumes' { $out = [ordered]@{ Volumes = @($state.volumes | ForEach-Object { ConvertTo-VolumeDoc $_ }) } }
  'create-volume' {
    $m = [regex]::Match((Get-Option '--tag-specifications'), 'Key=agentspace-letter,Value=([D-G])\}')
    $v = @{ id = $state.newId; letter = $m.Groups[1].Value; size = [int](Get-Option '--size'); instance = '' }
    $state.volumes = @($state.volumes) + @($v)
    $out = ConvertTo-VolumeDoc $v
  }
  'attach-volume' { (Get-Volume).instance = Get-Option '--instance-id'; $out = [ordered]@{ State = 'attaching' } }
  'detach-volume' { (Get-Volume).instance = ''; $out = [ordered]@{ State = 'detaching' } }
  'delete-volume' { $id = Get-Option '--volume-id'; $state.volumes = @($state.volumes | Where-Object { $_.id -cne $id }) }
  'modify-volume' { (Get-Volume).size = [int](Get-Option '--size'); $out = [ordered]@{ VolumeModification = [ordered]@{ ModificationState = 'modifying' } } }
  default { [Console]::Error.Write("An error occurred (Unexpected) when calling $($argv[1])"); $code = 254 }
}
[IO.File]::WriteAllText($stateFile, (ConvertTo-Json -InputObject $state -Depth 8))
if ($null -ne $out) { [Console]::Out.Write((ConvertTo-Json -InputObject $out -Depth 8)); [Console]::Out.Flush() }
exit $code
'@

# The stand-in `ssh`: it logs its arguments to `ssh-standin-calls.log` and `ssh` with the step to `order.log`,
# prints the host's one line and exits 0; while the file `ssh.fail` is beside it, it prints a line on stderr and
# exits 1 instead. It reads nothing and starts no program.
$sshStandInScript = @'
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$argv = [string[]]$args
[IO.File]::AppendAllText((Join-Path $dir 'ssh-standin-calls.log'), ((ConvertTo-Json -InputObject $argv -Compress) + "`n"))
$text = [string]$argv[$argv.Count - 1]
$m = [regex]::Match($text, '-EncodedCommand ([A-Za-z0-9+/=]+)')
if ($m.Success) { $text = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($m.Groups[1].Value)) }
$step = if ($text -cmatch '-Release|agentspace-disk release ') { 'release' } elseif ($text -cmatch '-SetUp|agentspace-disk set-up ') { 'setup' } else { 'other' }
[IO.File]::AppendAllText((Join-Path $dir 'order.log'), ("ssh " + $step + "`n"))
if (Test-Path -LiteralPath (Join-Path $dir 'ssh.fail')) { [Console]::Error.Write("The stand-in's host did not do it.`n"); exit 1 }
if ($text -cmatch 'agentspace-disk set-up ') { [Console]::Out.Write("/data/d: 196.7 GiB, 186.6 GiB free`n") }
elseif ($text -cmatch 'agentspace-disk release ') { [Console]::Out.Write("/data/d is let go of.`n") }
else { [Console]::Out.Write("D: 200.0 GiB, 199.9 GiB free`n") }
exit 0
'@

# ---- The judging functions: they take what a run gave and return problems, and print nothing ----

function Get-DkLines([string]$Text) {
  return , @(($Text -replace "`r`n", "`n") -split "`n" | Where-Object { $_.Trim() -ne '' })
}
# The exit code, and stderr's lines exactly and in order.
function Add-DkRunProblems {
  param($Problems, $Run, [int]$Exit, [string[]]$Stderr = @(), [string]$Label)
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out"); return }
  if ($Run.ExitCode -ne $Exit) { $Problems.Add("${Label}: exit $($Run.ExitCode), not $Exit") }
  $lines = Get-DkLines $Run.Stderr
  if (($lines -join "`n") -cne (@($Stderr) -join "`n")) {
    $at = 0
    while ($at -lt $lines.Count -and $at -lt @($Stderr).Count -and $lines[$at] -ceq @($Stderr)[$at]) { $at++ }
    $Problems.Add("${Label}: stderr has $($lines.Count) lines, not $(@($Stderr).Count), and first differs at line $($at + 1)")
  }
}
function Add-DkStdoutProblems {
  param($Problems, $Run, [string[]]$Stdout = @(), [string]$Label)
  if (((Get-DkLines $Run.Stdout) -join "`n") -cne (@($Stdout) -join "`n")) { $Problems.Add("${Label}: stdout has $((Get-DkLines $Run.Stdout).Count) lines, not the $(@($Stdout).Count) expected") }
}
# The calls logged by a stand-in, as an array of string arrays, in order.
function Get-DkCallList([string]$Log) {
  if (-not (Test-Path -LiteralPath $Log -PathType Leaf)) { return , @() }
  $out = [System.Collections.Generic.List[object]]::new()
  foreach ($line in @(Get-Content -LiteralPath $Log | Where-Object { $_.Trim() -ne '' })) {
    $out.Add([string[]]@(ConvertFrom-Json -InputObject $line))
  }
  return , $out.ToArray()
}
# One AWS call as docs/operator.md gives it: the service, the operation, the region and the output, then the rest.
function Get-DkAws([string]$Operation, [string[]]$Rest = @()) {
  return , @(@('ec2', $Operation, '--region', 'us-east-2', '--output', 'json') + @($Rest))
}
function Get-DkRead([string]$Platform = 'windows/amd64') {
  return , (Get-DkAws 'describe-volumes' @('--filters', "Name=tag:agentspace-project,Values=$project", "Name=tag:agentspace-platform,Values=$Platform"))
}
# The one command a Linux host is sent, as docs/operator.md gives it, with agentspace-disk's arguments.
function Get-DkLinuxStep([string]$Arguments) {
  return "if test -x /usr/local/sbin/agentspace-disk; then exec sudo -n /usr/local/sbin/agentspace-disk $Arguments; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
}
# The problems of the ssh calls to the linux/arm64 host: -Want holds agentspace-disk's arguments, one a call.
function Add-DkLinuxSshProblems {
  param($Problems, [object[]]$Calls, [string[]]$Want, [string]$Label)
  if (@($Calls).Count -ne @($Want).Count) { $Problems.Add("${Label}: $(@($Calls).Count) ssh calls, not $(@($Want).Count)") }
  $n = [Math]::Min(@($Calls).Count, @($Want).Count)
  for ($c = 0; $c -lt $n; $c++) {
    $a = [string[]]$Calls[$c]
    if ($a.Count -ne 4 -or $a[0] -cne '-o' -or $a[1] -cne 'ClearAllForwardings=yes' -or $a[2] -cne $linuxAlias) {
      $Problems.Add("${Label}: ssh $($c + 1) is not -o ClearAllForwardings=yes, the host's alias and one remote command"); continue
    }
    if ($a[3] -cne (Get-DkLinuxStep $Want[$c])) { $Problems.Add("${Label}: ssh $($c + 1) is not the Linux host's step with its arguments") }
  }
}
function Get-DkInstanceCall { return , (Get-DkAws 'describe-instances' @('--instance-ids', $instance)) }
function Add-DkCallProblems {
  param($Problems, [object[]]$Calls, [object[]]$Expected, [string]$Label)
  if (@($Calls).Count -ne @($Expected).Count) { $Problems.Add("${Label}: $(@($Calls).Count) AWS calls, not $(@($Expected).Count)") }
  $n = [Math]::Min(@($Calls).Count, @($Expected).Count)
  for ($c = 0; $c -lt $n; $c++) {
    if ((@($Calls[$c]) -join "`n") -cne (@($Expected[$c]) -join "`n")) { $Problems.Add("${Label}: AWS call $($c + 1) differs"); return }
  }
}
# The problems of the ssh calls: -Want names each as `setup <letter> <GiB> <volume>` or `release <volume>`, each an
# `ssh -o ClearAllForwardings=yes <alias> <remote command>` whose command, decoded when it is encoded, runs
# agentspace-disk.ps1 with that step and no other.
function Add-DkSshProblems {
  param($Problems, [object[]]$Calls, [string[]]$Want, [string]$Label)
  if (@($Calls).Count -ne @($Want).Count) { $Problems.Add("${Label}: $(@($Calls).Count) ssh calls, not $(@($Want).Count)") }
  $n = [Math]::Min(@($Calls).Count, @($Want).Count)
  for ($c = 0; $c -lt $n; $c++) {
    $a = [string[]]$Calls[$c]
    if ($a.Count -ne 4 -or $a[0] -cne '-o' -or $a[1] -cne 'ClearAllForwardings=yes' -or $a[2] -cne $alias) {
      $Problems.Add("${Label}: ssh $($c + 1) is not -o ClearAllForwardings=yes, the host's alias and one remote command"); continue
    }
    $text = $a[3]
    $m = [regex]::Match($text, '-EncodedCommand ([A-Za-z0-9+/=]+)')
    if ($m.Success) { $text = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($m.Groups[1].Value)) }
    $w = $Want[$c] -split ' '
    if ($text -cnotmatch 'agentspace-disk\.ps1') { $Problems.Add("${Label}: ssh $($c + 1) does not run agentspace-disk.ps1") }
    if ($w[0] -ceq 'setup') {
      $ok = $text -cmatch '-SetUp\b' -and $text -cnotmatch '-Release\b' -and
        $text -cmatch ('-Letter\s+[''"]?' + $w[1] + '\b') -and $text -cmatch ('-GiB\s+[''"]?' + $w[2] + '\b') -and
        $text -cmatch ('-Volume\s+[''"]?' + $w[3] + '\b')
      if (-not $ok) { $Problems.Add("${Label}: ssh $($c + 1) does not ask for the set-up of disk $($w[1]): at $($w[2]) GiB with its volume") }
    } else {
      $ok = $text -cmatch '-Release\b' -and $text -cnotmatch '-SetUp\b' -and $text -cmatch ('-Volume\s+[''"]?' + $w[1] + '\b')
      if (-not $ok) { $Problems.Add("${Label}: ssh $($c + 1) does not ask for the release of the volume") }
    }
  }
}
function Write-DkResult {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyCollection()][System.Collections.Generic.List[string]]$Problems)
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($Problems -join '; ')) }
}

$h = New-ConformanceHome
try {
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  $gate = Test-AwsUnreachable -ConformanceHome $h
  $gateName = "${sec}: The AWS gate: aws sts get-caller-identity fails under the harness's environment"
  if (-not $gate.Unreachable) {
    Write-ConformanceResult -Name $gateName -Status SKIPPED -Reason $gate.Reason
  } elseif (-not $program) {
    Write-ConformanceResult -Name $gateName -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'
  } else {
    # ---- The throwaway home: the stand-ins, the host's record and a lease state file with no lease ----
    $pwshPath = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    $aws = New-OperatorStandIn -ConformanceHome $h -Name 'aws' -Body @(
      ('"' + $pwshPath + '" -NoProfile -File "%~dp0aws-standin.ps1" %*'),
      'exit /b %ERRORLEVEL%')
    $ssh = New-OperatorStandIn -ConformanceHome $h -Name 'ssh' -Body @(
      ('"' + $pwshPath + '" -NoProfile -File "%~dp0ssh-standin.ps1" %*'),
      'exit /b %ERRORLEVEL%')
    $standins = Split-Path -Parent $aws
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $standins 'aws-standin.ps1')), $awsStandInScript)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $standins 'ssh-standin.ps1')), $sshStandInScript)
    $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
    $env0 = @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_SSH_CMD = $ssh; AGENTSPACE_SCP_CMD = $trip['AGENTSPACE_SCP_CMD'] }
    $awsLog = Join-Path $standins 'aws-standin-calls.log'
    $wrapperLog = Join-Path $standins 'aws-calls.log'
    $sshLog = Join-Path $standins 'ssh-standin-calls.log'
    $orderLog = Join-Path $standins 'order.log'
    $sshFail = Join-Path $standins 'ssh.fail'
    $awsFail = Join-Path $standins 'aws.fail'
    $detachFail = Join-Path $standins 'detach.fail'
    $stateFile = Join-Path $standins 'disk-state.json'
    $agentspaceDir = Join-Path $h.UserProfile '.agentspace'
    $hostsFile = Join-Path $agentspaceDir 'hosts.json'
    $utf8 = [Text.UTF8Encoding]::new($false)
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $h.StateDir) | Out-Null
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $h.StateDir 'leases.json')), $utf8.GetBytes('{"version":0,"leases":[]}' + "`n"))
    $hostsText = '{"version":0,"hosts":[{"project":"' + $project + '","platform":"windows/amd64","stack":"' + $stack + '","state":"ready","instance_id":"' + $instance + '","instance_type":"g6.4xlarge"}]}' + "`n"

    $linuxHostsText = '{"version":0,"hosts":[{"project":"' + $project + '","stack":"' + $linuxStack + '","state":"ready","instance_id":"' + $instance + '","instance_type":"m9g.xlarge"}]}' + "`n"

    # A volume of the stand-in: attached to the host's instance, or -Free.
    function New-DkVolume([string]$Id, [string]$Letter, [int]$Size, [switch]$Free) {
      @{ id = $Id; letter = $Letter; size = $Size; instance = $(if ($Free) { '' } else { $instance }) }
    }
    function Reset-DkLogs {
      foreach ($f in @($awsLog, $wrapperLog, $sshLog, $orderLog, $sshFail, $awsFail, $detachFail)) {
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $f) -Force }
      }
    }
    # -Linux makes the home and the stand-in those of the project's linux/arm64 host.
    function Reset-Dk([object[]]$Volumes = @(), [switch]$Linux, [string]$Running = 'running') {
      Reset-DkLogs
      $state = [ordered]@{ project = $project; host = $(if ($Linux) { $project } else { $hostName }); platform = $(if ($Linux) { 'linux/arm64' } else { 'windows/amd64' }); zone = $zone; running = $Running; newId = $volD; volumes = @($Volumes) }
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $stateFile), (ConvertTo-Json -InputObject $state -Depth 6))
      [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $hostsFile), $utf8.GetBytes($(if ($Linux) { $linuxHostsText } else { $hostsText })))
    }
    function Invoke-Dk([string[]]$Arguments) {
      Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments $Arguments -Environment $env0 -TimeoutSeconds $deadlineSeconds
    }
    function Get-DkDisk([string[]]$More = @()) { Invoke-Dk (@('disk', '-Host', $project, '-Platform', 'windows/amd64') + $More) }
    function Get-DkLinuxDisk([string[]]$More = @()) { Invoke-Dk (@('disk', '-Host', $project, '-Platform', 'linux/arm64') + $More) }
    function Get-DkOrder {
      if (-not (Test-Path -LiteralPath $orderLog -PathType Leaf)) { return , @() }
      return , @(Get-Content -LiteralPath $orderLog | Where-Object { $_.Trim() -ne '' })
    }
    # The AWS calls made, by the larger of the two logs: the stand-in's own and the .cmd wrapper's plain lines.
    function Get-DkCallCount {
      $wrapped = 0
      if (Test-Path -LiteralPath $wrapperLog -PathType Leaf) { $wrapped = @(Get-Content -LiteralPath $wrapperLog | Where-Object { $_.Trim() -ne '' }).Count }
      return [Math]::Max(@((Get-DkCallList $awsLog)).Count, $wrapped)
    }

    # ---- DK1: the list ----
    Reset-Dk @((New-DkVolume $volE 'E' 64 -Free), (New-DkVolume $volD 'D' 200))
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkDisk
    Add-DkRunProblems $p $r 0 @("D:        200 GiB gp3 ($volD), attached", "E:        64 GiB gp3 ($volE), not attached") 'Two disks'
    Add-DkStdoutProblems $p $r @() 'Two disks'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(, (Get-DkRead)) 'Two disks'
    Reset-Dk @()
    $r = Get-DkDisk
    Add-DkRunProblems $p $r 0 @('Disks     none') 'No disk'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(, (Get-DkRead)) 'No disk'
    Write-DkResult "${sec}: DK1 disk lists each disk in the order of the letters after one read, or says Disks none $noPlant" $p

    # ---- DK6: refusals with no AWS call ----
    Reset-Dk @((New-DkVolume $volD 'D' 200))
    $p = [System.Collections.Generic.List[string]]::new()
    $head = @('disk', '-Host', $project, '-Platform', 'windows/amd64')
    $refusals = @(
      @{ Label = 'A letter'; Args = $head + @('-Add', 'C', '-GiB', '64'); Line = "agentspace: -Add MUST be a disk's letter, D, E, F or G, not 'C'." },
      @{ Label = 'A -Confirm'; Args = $head + @('-Remove', 'D', '-Confirm', "${hostName}:E"); Line = "agentspace: -Confirm '${hostName}:E' is not the disk's name, '${hostName}:D'; nothing was removed." },
      @{ Label = 'No -GiB'; Args = $head + @('-Add', 'D'); Line = 'agentspace: disk -Add needs -GiB <n>.' },
      @{ Label = 'No platform'; Args = @('disk', '-Host', $project); Line = 'agentspace: disk needs -Platform linux/arm64, linux/amd64 or windows/amd64.' },
      @{ Label = 'A large Linux disk'; Args = @('disk', '-Host', $project, '-Platform', 'linux/arm64', '-Add', 'D', '-GiB', '513'); Line = "agentspace: -GiB MUST be from 32 to 512 for disk -Add, not '513'; the disk's speed needs 32 GiB or more." },
      @{ Label = '-DiscardWork with no -Remove'; Args = @('disk', '-Host', $project, '-Platform', 'linux/arm64', '-DiscardWork'); Line = "agentspace: -DiscardWork applies to disk's -Remove alone." },
      @{ Label = '-DiscardWork for Windows'; Args = $head + @('-Remove', 'D', '-Confirm', "${hostName}:D", '-DiscardWork'); Line = 'agentspace: -DiscardWork is not for a windows/amd64 host, whose disks are removed with no look for work.' })
    foreach ($case in $refusals) {
      $r = Invoke-Dk ([string[]]$case.Args)
      Add-DkRunProblems $p $r 1 @($case.Line) $case.Label
    }
    if ((Get-DkCallCount) -ne 0) { $p.Add("The runs made $(Get-DkCallCount) AWS calls, not 0") }
    Write-DkResult "${sec}: DK6 disk refuses a letter, another disk's -Confirm, -Add with no -GiB, no platform, a Linux disk past 512 GiB and a misplaced -DiscardWork, each with its line and no AWS call $noPlant" $p

    # ---- DK7: retire of a host with a disk ----
    Reset-Dk @((New-DkVolume $volD 'D' 200))
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Dk @('retire', '-Host', $project, '-Platform', 'windows/amd64', '-Confirm', $hostName)
    Add-DkRunProblems $p $r 1 @("agentspace: Host '$hostName' still has disk D: (200 GiB), so it is not retired. Remove it first with 'agentspace-operator disk -Host $project -Platform windows/amd64 -Remove D -Confirm ${hostName}:D'.") 'retire'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(, (Get-DkRead)) 'retire'
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($hostsFile)) -cne [Convert]::ToBase64String($utf8.GetBytes($hostsText))) { $p.Add('hosts.json changed') }
    Write-DkResult "${sec}: DK7a retire of a windows/amd64 host with a disk is refused, naming it and the command, after one AWS call, with the registry unchanged $noPlant" $p

    Reset-Dk @((New-DkVolume $volD 'D' 200))
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $awsFail), '1')
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Dk @('retire', '-Host', $project, '-Platform', 'windows/amd64', '-Confirm', $hostName)
    Add-DkRunProblems $p $r 1 @('agentspace: An error occurred (UnauthorizedOperation) when calling the DescribeVolumes operation: You are not authorized') 'retire'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(, (Get-DkRead)) 'retire'
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($hostsFile)) -cne [Convert]::ToBase64String($utf8.GetBytes($hostsText))) { $p.Add('hosts.json changed') }
    Write-DkResult "${sec}: DK7b retire whose read of the disks fails is refused with the read's text, after one AWS call, with the registry unchanged (plant dk4-read-passes)" $p

    Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Dk @('retire', '-Host', $project, '-Confirm', $project)
    Add-DkRunProblems $p $r 1 @("agentspace: Host '$project' still has disk D: (200 GiB), so it is not retired. Remove it first with 'agentspace-operator disk -Host $project -Platform linux/arm64 -Remove D -Confirm ${project}:D'.") 'retire'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(, (Get-DkRead 'linux/arm64')) 'retire'
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($hostsFile)) -cne [Convert]::ToBase64String($utf8.GetBytes($linuxHostsText))) { $p.Add('hosts.json changed') }
    Write-DkResult "${sec}: DK7c retire of a linux/arm64 host with a disk is refused, naming it and the command, after one AWS call, with the registry unchanged $noPlant" $p

    # ---- DK11: -Remove from a stopped Linux host ----
    Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux -Running 'stopped'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D")
    Add-DkRunProblems $p $r 1 @("agentspace: Host '$project' is not running, so nobody can look for work on disk D: and it was not removed. Take a lease, then run this again; or give -DiscardWork to delete it with no look.") 'Remove'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkInstanceCall)) 'Remove'
    Reset-DkLogs
    $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D", '-DiscardWork')
    Add-DkRunProblems $p $r 0 @('Removing disk D: and everything on it...', "Disk D: of '$project' is gone.") 'Remove with -DiscardWork'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
      (Get-DkRead 'linux/arm64'), (Get-DkInstanceCall),
      (Get-DkAws 'detach-volume' @('--volume-id', $volD)), (Get-DkRead 'linux/arm64'),
      (Get-DkAws 'delete-volume' @('--volume-id', $volD))) 'Remove with -DiscardWork'
    Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() 'Remove with -DiscardWork'
    Write-DkResult "${sec}: DK11 disk -Remove from a stopped Linux host is refused after its two reads, and with -DiscardWork detaches and deletes with no ssh $noPlant" $p

    # ---- The cases that sign for the host ----
    $signedNames = @(
      "${sec}: DK2 disk -Add from nothing makes, attaches and sets up the disk, in order (no plant: none made for this case)",
      "${sec}: DK3 disk -Add whose host step failed is finished by the same command, with no second volume (plant dk5-second-volume)",
      "${sec}: DK4 disk -Grow changes the volume to the total and has the host grow its file system to it $noPlant",
      "${sec}: DK5a disk -Remove from a running host has the host release it, then detaches it, then deletes it $noPlant",
      "${sec}: DK5b disk -Remove whose release failed makes neither a detach nor a delete $noPlant",
      "${sec}: DK8 disk -Add to a Linux host attaches at /dev/sdf and runs agentspace-disk set-up, in order (plant dk8-windows-device)",
      "${sec}: DK9 disk -Remove whose Linux release failed makes neither a detach nor a delete (plant dk9-release-unheeded)",
      "${sec}: DK10 disk -Remove that fails after the Linux host let go says how to finish it (plant dk10-finish-without-discard)")
    if (-not $h.CaReady) {
      foreach ($n in $signedNames) { Write-ConformanceResult -Name $n -Status SKIPPED -Reason $h.CaReason }
    } else {
      # ---- DK2: -Add from nothing ----
      Reset-Dk @()
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Add', 'd', '-GiB', '200')
      Add-DkRunProblems $p $r 0 @("Making disk D: of 200 GiB for '$hostName'...", 'Attaching disk D:...', 'Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") 'Add'
      Add-DkStdoutProblems $p $r @($hostLine) 'Add'
      $tags = "ResourceType=volume,Tags=[{Key=Name,Value=$hostName-D},{Key=agentspace-project,Value=$project},{Key=agentspace-platform,Value=windows/amd64},{Key=agentspace-letter,Value=D}]"
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
        (Get-DkInstanceCall), (Get-DkRead),
        (Get-DkAws 'create-volume' @('--availability-zone', $zone, '--volume-type', 'gp3', '--size', '200', '--iops', '16000', '--throughput', '1000', '--encrypted', '--tag-specifications', $tags)),
        (Get-DkRead),
        (Get-DkAws 'attach-volume' @('--volume-id', $volD, '--instance-id', $instance, '--device', 'xvdf')),
        (Get-DkRead)) 'Add'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 200 $volD") 'Add'
      Write-DkResult $signedNames[0] $p

      # ---- DK3: -Add resumed ----
      Reset-Dk @()
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Add', 'D', '-GiB', '200')
      Add-DkRunProblems $p $r 1 @("Making disk D: of 200 GiB for '$hostName'...", 'Attaching disk D:...', 'Setting disk D: up on the host...', "The stand-in's host did not do it.", 'agentspace: The host did not set disk D: up; the volume is made and attached, and running the same command again goes on from there. The line above says why.') 'The first add'
      Reset-DkLogs
      $r = Get-DkDisk @('-Add', 'D', '-GiB', '200')
      Add-DkRunProblems $p $r 0 @('Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") 'The second add'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkRead)) 'The second add'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 200 $volD") 'The second add'
      Write-DkResult $signedNames[1] $p

      # ---- DK4: -Grow ----
      Reset-Dk @((New-DkVolume $volD 'D' 200))
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Grow', 'D', '-GiB', '100')
      Add-DkRunProblems $p $r 0 @('Growing disk D: from 200 to 300 GiB...', 'Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") 'Grow'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkRead), (Get-DkAws 'modify-volume' @('--volume-id', $volD, '--size', '300'))) 'Grow'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 300 $volD") 'Grow'
      Write-DkResult $signedNames[2] $p

      # ---- DK5: -Remove from a running host ----
      Reset-Dk @((New-DkVolume $volD 'D' 200))
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Remove', 'D', '-Confirm', "${hostName}:D")
      Add-DkRunProblems $p $r 0 @('Removing disk D: and everything on it...', "Disk D: of '$hostName' is gone.") 'Remove'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
        (Get-DkRead), (Get-DkInstanceCall),
        (Get-DkAws 'detach-volume' @('--volume-id', $volD)), (Get-DkRead),
        (Get-DkAws 'delete-volume' @('--volume-id', $volD))) 'Remove'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("release $volD") 'Remove'
      if (((Get-DkOrder) -join ',') -cne 'aws describe-volumes,aws describe-instances,ssh release,aws detach-volume,aws describe-volumes,aws delete-volume') { $p.Add('Remove: the release did not come between the read of the instance and the detach') }
      Write-DkResult $signedNames[3] $p

      Reset-Dk @((New-DkVolume $volD 'D' 200))
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Remove', 'D', '-Confirm', "${hostName}:D")
      Add-DkRunProblems $p $r 1 @("The stand-in's host did not do it.", 'agentspace: The host did not let go of disk D:, so it was not removed. Stop the host with down, then run this again.') 'Remove, refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead), (Get-DkInstanceCall)) 'Remove, refused'
      Write-DkResult $signedNames[4] $p

      # ---- DK8: -Add from nothing to a Linux host ----
      Reset-Dk @() -Linux
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Add', 'D', '-GiB', '200')
      Add-DkRunProblems $p $r 0 @("Making disk D: of 200 GiB for '$project'...", 'Attaching disk D:...', 'Setting disk D: up on the host...', "Disk D: is ready on '$project'.") 'Add'
      Add-DkStdoutProblems $p $r @($linuxHostLine) 'Add'
      $tags = "ResourceType=volume,Tags=[{Key=Name,Value=$project-D},{Key=agentspace-project,Value=$project},{Key=agentspace-platform,Value=linux/arm64},{Key=agentspace-letter,Value=D}]"
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
        (Get-DkInstanceCall), (Get-DkRead 'linux/arm64'),
        (Get-DkAws 'create-volume' @('--availability-zone', $zone, '--volume-type', 'gp3', '--size', '200', '--iops', '16000', '--throughput', '1000', '--encrypted', '--tag-specifications', $tags)),
        (Get-DkRead 'linux/arm64'),
        (Get-DkAws 'attach-volume' @('--volume-id', $volD, '--instance-id', $instance, '--device', '/dev/sdf')),
        (Get-DkRead 'linux/arm64')) 'Add'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("set-up --volume $volD --letter D --gib 200") 'Add'
      Write-DkResult $signedNames[5] $p

      # ---- DK9: a Linux release that fails ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D")
      Add-DkRunProblems $p $r 1 @("The stand-in's host did not do it.", 'agentspace: The host did not let go of disk D:, so it was not removed. The lines above say why.') 'Remove, refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkInstanceCall)) 'Remove, refused'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("release --volume $volD --letter D") 'Remove, refused'
      Write-DkResult $signedNames[6] $p

      # ---- DK10: a detach that fails after the Linux host let go ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $detachFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D")
      Add-DkRunProblems $p $r 1 @('Removing disk D: and everything on it...', 'agentspace: An error occurred (IncorrectState) when calling the DetachVolume operation: planted', "agentspace: The host found no work in git that is only on disk D: of '$project', and let go of it, but it is not deleted. Finish with 'agentspace-operator disk -Host $project -Platform linux/arm64 -Remove D -Confirm ${project}:D -DiscardWork'.") 'Remove, detach refused'
      Add-DkStdoutProblems $p $r @('/data/d is let go of.') 'Remove, detach refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkInstanceCall), (Get-DkAws 'detach-volume' @('--volume-id', $volD))) 'Remove, detach refused'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("release --volume $volD --letter D") 'Remove, detach refused'
      Write-DkResult $signedNames[7] $p
    }
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-disk.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
