#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `disk` command and of `retire`'s refusal of a host that still has a disk
# (docs/operator.md, "disk" and "retire"; D206 E2 to E5; docs/conformance.md, "E1.15-T01-S03's cases"), of what
# `disk` does for a Linux host (D209 X3 to X15; "E1.15-T02-S09's cases"), and of a disk's name and
# the raising of a disk that is there (D217 to D219; "E1.16-T01-S07's cases and plants"), and of the new name
# that `disk -Rename` gives a disk of a Linux host (D219 N5; "E1.16-T02-S04's cases and plants"), and of a disk
# asked for by its size alone (D230 X2 to X4, D234 P4 and P6; "E1.17-T01-S02's cases and plants").
# Cards #0546 (E1.15-T01-S03), #0567 (E1.15-T02-S09), #0607 (E1.16-T01-S07), #0611 (E1.16-T02-S04) and #0625
# (E1.17-T01-S02).
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it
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
#   DK1  The list: one line for each disk with its size, kind, IOPS and MiB/s, on stderr, after one read; on
#        Linux the letters before the names, a name winning over a letter, every label padded to the longest,
#        and a figure AWS did not give left out; with no disk, `Disks     none`.
#   DK2  -Add from nothing: the AWS calls in order, the tags, the volume's kind, 3,000 IOPS and 125 MiB/s
#        among them, then one ssh that runs agentspace-disk.ps1 -SetUp with the volume, the letter and the size.
#   DK3  -Add whose host step fails exits 1 with operator.md's line, and the same command again makes, changes
#        and attaches nothing, says the disk has what was asked, and runs the host's step.
#   DK4  -Grow changes the volume to the total, and runs the host's step with the total.
#   DK5  -Remove from a running host: the host's release before the detach, the delete last (a); a release that
#        fails leaves the volume attached, with neither a detach nor a delete (b).
#   DK6  Refusals with no AWS call: a letter, a -Confirm that is not the disk's name, -Add with no -GiB, no
#        -Platform, a size under 32 GiB or past the platform's largest, -DiscardWork without -Remove,
#        -DiscardWork for a windows/amd64 host, a name on windows/amd64, a letter that no disk has and a name
#        that says nothing on Linux, -Iops and -Mbps wherever the line has them, and a -Confirm that is not a
#        named disk's name. A help argument still wins, and a GitHub token's refusal comes first.
#   DK7  retire of a host with a disk is refused, naming it, after one AWS call, and the registry is unchanged
#        (a); so is a retire whose read of the disks fails, with the read's own text (b); and a retire of a
#        linux/arm64 host with a disk is refused as a Windows host's is (c).
#   DK8  -Add of a name to a linux/arm64 host from nothing: the reads filter on its platform, the host's check
#        over ssh comes before create-volume, the tags carry the name, the disk is attached at the first device
#        the instance does not use, and one ssh runs agentspace-disk set-up with --name.
#   DK9  -Remove from a running linux/arm64 host whose release fails makes neither a detach nor a delete: a
#        letter's (a), and a name's, released by --name (b).
#   DK10 -Remove from a running linux/arm64 host whose detach fails after the release ends with the line that
#        says how to finish it.
#   DK11 -Remove from a stopped linux/arm64 host is refused after its two reads, and with -DiscardWork
#        detaches and deletes with no ssh.
#   DK12 -Add of more than a disk has raises it by one modify-volume that names its size alone, whatever the
#        disk's speed, or whether AWS gives one, and then runs the host's set-up with the new size.
#   DK13 -Add of no more than a disk has, a faster or a slower one, changes nothing in AWS, says so, and still
#        runs the host's step; so does one whose last change AWS still makes but gives the size asked.
#   DK14 AWS's refusal of a fifth change in 24 hours gives its line, with no host's step.
#   DK15 AWS still making its last change gives its line, with no host's step: as the read of the changes shows
#        it, with no modify-volume (a), and as AWS refuses a -Grow's change (b).
#   DK16 -Add of a letter that a linux/arm64 host has no disk of is refused after its reads, with no change
#        in AWS and no ssh.
#   DK17 -Rename of a letter on a linux/arm64 host: the reads, the mark, one ssh that runs agentspace-disk
#        rename with --volume and --to, the two tags of the new name, then the letter's tag and the mark taken
#        away, with the exact arguments and lines.
#   DK18 -Rename that the host refuses changes no tag but the mark, and exits 1 with operator.md's line.
#   DK19 -Rename refused after its reads, with no ssh: a name that another disk has, no disk of either name,
#        a disk not attached, another disk's mark for that name, and the disk's own mark for a third; and one done
#        already, with a letter's tag left or none, says so and exits 0.
#   DK20 -Rename whose create-tags fails after the host's step says how to finish, and the same command does.
#   DK21 The command line's refusals of a rename, with no AWS call.
#   DK22 -Add of the new name after such a run takes that volume and makes no other: the host's check, its set-up
#        by the new name at the size it has, the tags, then the raise when more is asked, and the set-up again.
#   DK23 -Rename whose mark AWS refuses says why, and the host is not asked.
#   DK24 -Rename of a disk that AWS calls by the new name already and that still has its mark takes the tags left
#        away, with no ssh.
#   DK25 -Add of the new name of a marked disk whose host refuses the set-up: no modify-volume and no tag changed.
#
# Each case's tag is in the form scripts\plant-verdict.ps1 reads, `(no plant: <why>)`, or names its plant
# (conformance/operator/plants).
#
# WHAT WAS SHOWN, AND HOW. This file runs on Windows alone: the harness ends a run elsewhere with its one
# SKIPPED line. Its judgments were shown on the EC2 host, on linux/arm64, in a scratch driver that stands in
# for the harness's functions (a throwaway home, the process runner, the result line, a shell file for each
# .cmd) and runs this file's own two stand-in scripts as written:
# 1. Against the Rust operator built from ec1f6bbb: DK1, DK6, DK7a to DK7c, DK11, DK14, DK15a, DK15b and DK16
#    passed. The other eleven results sign for the host, which only Windows can do, so they were skipped.
# 2. Against a scratch fake of the operator, a small pwsh program written from the story's pins: all 21 results
#    passed, and loosened copies of the fake failed the results they were loosened for and no others
#    (docs/conformance.md, "E1.16-T01-S07's cases and plants", names each).
# Not shown that way, and why: the eleven results above against the Rust operator, the plants' results here,
# the Windows `.cmd` wrappers and the quoting of an argument through cmd.exe, and the harness's own functions.
# DK17 to DK25, and the 21 before them again, were shown in the same kind of driver, on linux/arm64, against
# the Rust operator built from #0611's working tree: DK19, DK21, DK23 and DK24, which sign for no host, as it
# was built; and all 30 against a copy of the source with the access rules that are built for Windows alone
# stubbed as owner-only, so that it signs. Loosened copies of that copy failed DK17 to DK25 as
# docs/conformance.md, "E1.16-T02-S04's cases and plants", says, and each of the committed plants dk13 to dk16
# failed the result tagged with it. No run of them on Windows was made there.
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
$volF = 'vol' + '-' + '0f0f0f0f0f0f0f0f0'
$diskName = 'agentspace-git-repo'
$advice = 'Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage.'
$zone = 'us-east-2a'
$alias = "agentspace-host.$hostName"
$hostLine = 'D: 200.0 GiB, 199.9 GiB free'
# The project's linux/arm64 host, whose name is the project's own (D209).
$linuxStack = 'agentspace-host-xpired'
$linuxAlias = "agentspace-host.$project"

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
    [ordered]@{ Key = 'Name'; Value = "$($state.host)-$(if ($v.name) { $v.name } else { $v.letter })" },
    [ordered]@{ Key = 'agentspace-project'; Value = $state.project },
    [ordered]@{ Key = 'agentspace-platform'; Value = $state.platform })
  if ($v.letter) { $tags += [ordered]@{ Key = 'agentspace-letter'; Value = $v.letter } }
  if ($v.name) { $tags += [ordered]@{ Key = 'agentspace-name'; Value = $v.name } }
  if ($v.newName) { $tags += [ordered]@{ Key = 'agentspace-new-name'; Value = $v.newName } }
  $doc = [ordered]@{ VolumeId = $v.id; Size = $v.size; VolumeType = 'gp3'; State = $(if ($v.instance) { 'in-use' } else { 'available' }); AvailabilityZone = $state.zone; Attachments = $attachments; Tags = $tags }
  if ($v.iops) { $doc['Iops'] = $v.iops }
  if ($v.throughput) { $doc['Throughput'] = $v.throughput }
  return $doc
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
if ($argv[1] -ceq 'modify-volume' -and (Test-Path -LiteralPath (Join-Path $dir 'modify.fail'))) {
  $why = [IO.File]::ReadAllText((Join-Path $dir 'modify.fail'))
  [Console]::Error.Write("An error occurred ($why) when calling the ModifyVolume operation: planted")
  exit 254
}
# The tags after --tags, and which of a rename's calls this is: its mark, or the new name's own.
$tagArgs = @()
if ($argv[1] -ceq 'create-tags' -or $argv[1] -ceq 'delete-tags') {
  $tagArgs = @($argv | Select-Object -Skip ([Array]::IndexOf($argv, '--tags') + 1))
}
$tagFail = $null
if ($argv[1] -ceq 'create-tags' -and ($tagArgs -join ' ') -cmatch 'Key=agentspace-new-name,') { $tagFail = 'mark.fail' }
elseif ($argv[1] -ceq 'create-tags') { $tagFail = 'tags.fail' }
elseif ($argv[1] -ceq 'delete-tags') { $tagFail = 'untag.fail' }
if ($tagFail -and (Test-Path -LiteralPath (Join-Path $dir $tagFail))) {
  $operation = if ($argv[1] -ceq 'create-tags') { 'CreateTags' } else { 'DeleteTags' }
  [Console]::Error.Write("An error occurred (UnauthorizedOperation) when calling the $operation operation: planted")
  exit 254
}
switch ($argv[1]) {
  'create-tags' {
    $v = @($state.volumes | Where-Object { $_.id -ceq (Get-Option '--resources') })[0]
    foreach ($tag in $tagArgs) {
      $m = [regex]::Match($tag, '^Key=([^,]+),Value=(.*)$')
      if ($m.Groups[1].Value -ceq 'agentspace-name') { $v.name = $m.Groups[2].Value }
      elseif ($m.Groups[1].Value -ceq 'agentspace-new-name') { $v.newName = $m.Groups[2].Value }
    }
  }
  'delete-tags' {
    $v = @($state.volumes | Where-Object { $_.id -ceq (Get-Option '--resources') })[0]
    if ($tagArgs -ccontains 'Key=agentspace-letter') { $v.letter = '' }
    if ($tagArgs -ccontains 'Key=agentspace-new-name') { $v.newName = '' }
  }
  'describe-instances' {
    $mappings = @($state.devices | ForEach-Object { [ordered]@{ DeviceName = $_ } })
    $out = [ordered]@{ Reservations = @([ordered]@{ Instances = @([ordered]@{ InstanceId = (Get-Option '--instance-ids'); State = [ordered]@{ Name = $state.running }; Placement = [ordered]@{ AvailabilityZone = $state.zone }; InstanceType = 'g6.4xlarge'; BlockDeviceMappings = $mappings }) }) }
  }
  # The host's stack, with nothing under way: every form but the list asks before its first change (D252 A8).
  'describe-stacks' { $out = [ordered]@{ Stacks = @([ordered]@{ StackName = (Get-Option '--stack-name'); StackStatus = 'CREATE_COMPLETE' }) } }
  'describe-snapshots' { $out = [ordered]@{ Snapshots = @() } }
  'describe-volumes' { $out = [ordered]@{ Volumes = @($state.volumes | ForEach-Object { ConvertTo-VolumeDoc $_ }) } }
  'create-volume' {
    $spec = Get-Option '--tag-specifications'
    # A volume made beside one that is there has an ID of its own, so a disk made by mistake is told from it.
    $id = [string]$state.newId
    if (@($state.volumes | Where-Object { $_.id -ceq $id }).Count -gt 0) { $id = 'vol' + '-' + '0a0a0a0a0a0a0a0a0' }
    $v = @{ id = $id; size = [int](Get-Option '--size'); instance = ''; iops = [int](Get-Option '--iops'); throughput = [int](Get-Option '--throughput')
      letter = [regex]::Match($spec, 'Key=agentspace-letter,Value=([D-G])\}').Groups[1].Value
      name = [regex]::Match($spec, 'Key=agentspace-name,Value=([a-z0-9-]+)\}').Groups[1].Value }
    $state.volumes = @($state.volumes) + @($v)
    $out = ConvertTo-VolumeDoc $v
  }
  'attach-volume' { (Get-Volume).instance = Get-Option '--instance-id'; $out = [ordered]@{ State = 'attaching' } }
  'detach-volume' { (Get-Volume).instance = ''; $out = [ordered]@{ State = 'detaching' } }
  'delete-volume' { $id = Get-Option '--volume-id'; $state.volumes = @($state.volumes | Where-Object { $_.id -cne $id }) }
  'describe-volumes-modifications' { $out = [ordered]@{ VolumesModifications = @($state.mods) } }
  'modify-volume' {
    $v = Get-Volume
    foreach ($pair in @(@('--size', 'size'), @('--iops', 'iops'), @('--throughput', 'throughput'))) {
      $given = Get-Option $pair[0]
      if ($given -ne '') { $v[$pair[1]] = [int]$given }
    }
    $out = [ordered]@{ VolumeModification = [ordered]@{ VolumeId = $v.id; ModificationState = 'modifying'; TargetSize = $v.size; TargetIops = $v.iops; TargetThroughput = $v.throughput } }
  }
  default { [Console]::Error.Write("An error occurred (Unexpected) when calling $($argv[1])"); $code = 254 }
}
[IO.File]::WriteAllText($stateFile, (ConvertTo-Json -InputObject $state -Depth 8))
if ($null -ne $out) { [Console]::Out.Write((ConvertTo-Json -InputObject $out -Depth 8)); [Console]::Out.Flush() }
exit $code
'@

# The stand-in `ssh`: it logs its arguments to `ssh-standin-calls.log` and `ssh` with the step to `order.log`,
# prints the host's one line, none for a check, and exits 0; while the file `ssh.fail` is beside it, it prints a line on stderr and
# exits 1 instead. It reads nothing and starts no program.
$sshStandInScript = @'
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$argv = [string[]]$args
[IO.File]::AppendAllText((Join-Path $dir 'ssh-standin-calls.log'), ((ConvertTo-Json -InputObject $argv -Compress) + "`n"))
$text = [string]$argv[$argv.Count - 1]
$m = [regex]::Match($text, '-EncodedCommand ([A-Za-z0-9+/=]+)')
if ($m.Success) { $text = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($m.Groups[1].Value)) }
$step = if ($text -cmatch 'agentspace-disk rename ') { 'rename' } elseif ($text -cmatch '-Release|agentspace-disk release ') { 'release' } elseif ($text -cmatch '-SetUp|agentspace-disk set-up ') { 'setup' } elseif ($text -cmatch 'agentspace-disk check ') { 'check' } else { 'other' }
[IO.File]::AppendAllText((Join-Path $dir 'order.log'), ("ssh " + $step + "`n"))
if ((Test-Path -LiteralPath (Join-Path $dir 'ssh.fail')) -or ($step -ceq 'setup' -and (Test-Path -LiteralPath (Join-Path $dir 'setup.fail')))) { [Console]::Error.Write("The stand-in's host did not do it.`n"); exit 1 }
if ($step -ceq 'check') { exit 0 }
$named = [regex]::Match($text, '--(?:name|to) ([a-z0-9-]+)')
$place = if ($named.Success) { $named.Groups[1].Value } else { 'd' }
if ($step -ceq 'rename' -or $text -cmatch 'agentspace-disk set-up ') { [Console]::Out.Write("/data/${place}: 196.7 GiB, 186.6 GiB free`n") }
elseif ($text -cmatch 'agentspace-disk release ') { [Console]::Out.Write("/data/$place is let go of.`n") }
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
function Get-DkKept {
  return , (Get-DkAws 'describe-snapshots' @('--owner-ids', 'self', '--filters', "Name=tag:agentspace-project,Values=$project", 'Name=tag-key,Values=agentspace-kept'))
}
function Get-DkRead([string]$Platform = 'windows/amd64') {
  return , (Get-DkAws 'describe-volumes' @('--filters', "Name=tag:agentspace-project,Values=$project", "Name=tag:agentspace-platform,Values=$Platform"))
}
# The one command a Linux host is sent, as docs/operator.md gives it, with agentspace-disk's arguments.
function Get-DkLinuxStep([string]$Arguments) {
  return "if test -x /usr/local/sbin/agentspace-disk; then exec sudo -n /usr/local/sbin/agentspace-disk $Arguments; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
}
function Get-DkChangeRead { return , (Get-DkAws 'describe-volumes-modifications' @('--filters', "Name=volume-id,Values=$volD")) }
function Get-DkChange([int]$Size) {
  return , (Get-DkAws 'modify-volume' @('--volume-id', $volD, '--size', "$Size"))
}
# The problems of the command a Linux host is sent for a disk with a name. Its shell is not pinned byte for byte,
# as a letter's is: it runs agentspace-disk once with exactly these arguments, says what a host without the
# program or with one too old for names needs, and holds nothing that a quoted argument of cmd.exe would change.
function Add-DkNameStepProblems {
  param($Problems, [string]$Text, [string]$Arguments, [string]$Label)
  $program = 'sudo -n /usr/local/sbin/agentspace-disk '
  if ([regex]::Matches($Text, [regex]::Escape($program)).Count -ne 1 -or
    $Text -cnotmatch ([regex]::Escape($program + $Arguments) + '(?![A-Za-z0-9_-]| +-)')) { $Problems.Add("${Label}: does not run agentspace-disk once with exactly its arguments") }
  if (-not $Text.Contains('test -x /usr/local/sbin/agentspace-disk') -or
    -not $Text.Contains('agentspace-disk is not on this host; run agentspace-operator sync first')) { $Problems.Add("${Label}: says nothing for a host with no agentspace-disk") }
  if (-not $Text.Contains('agentspace-disk on this host is older than disks with names; run agentspace-operator sync first')) { $Problems.Add("${Label}: says nothing for an agentspace-disk that has no --name") }
  if ($Text -cmatch '[%"\\\r\n]') { $Problems.Add("${Label}: holds a percent, a quote, a backslash or a new line") }
}
# The problems of the command a Linux host is sent for a rename: as a name's, but it says what a host whose
# agentspace-disk cannot rename needs.
function Add-DkRenameStepProblems {
  param($Problems, [string]$Text, [string]$Arguments, [string]$Label)
  $program = 'sudo -n /usr/local/sbin/agentspace-disk '
  if ([regex]::Matches($Text, [regex]::Escape($program)).Count -ne 1 -or
    $Text -cnotmatch ([regex]::Escape($program + $Arguments) + '(?![A-Za-z0-9_-]| +-)')) { $Problems.Add("${Label}: does not run agentspace-disk once with exactly its arguments") }
  if (-not $Text.Contains('test -x /usr/local/sbin/agentspace-disk') -or
    -not $Text.Contains('agentspace-disk is not on this host; run agentspace-operator sync first')) { $Problems.Add("${Label}: says nothing for a host with no agentspace-disk") }
  if (-not $Text.Contains('agentspace-disk on this host cannot rename a disk yet; run agentspace-operator sync first')) { $Problems.Add("${Label}: says nothing for an agentspace-disk that cannot rename") }
  if ($Text -cmatch '[%"\\\r\n]') { $Problems.Add("${Label}: holds a percent, a quote, a backslash or a new line") }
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
    if ($Want[$c] -cmatch '^rename ') { Add-DkRenameStepProblems $Problems $a[3] $Want[$c] "${Label}: ssh $($c + 1)" }
    elseif ($Want[$c] -cmatch ' --name ') { Add-DkNameStepProblems $Problems $a[3] $Want[$c] "${Label}: ssh $($c + 1)" }
    elseif ($a[3] -cne (Get-DkLinuxStep $Want[$c])) { $Problems.Add("${Label}: ssh $($c + 1) is not the Linux host's step with its arguments") }
  }
}
function Get-DkInstanceCall { return , (Get-DkAws 'describe-instances' @('--instance-ids', $instance)) }
function Get-DkStackCall([string]$Name = $stack) { return , @('cloudformation', 'describe-stacks', '--region', 'us-east-2', '--output', 'json', '--stack-name', $Name) }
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
    $modifyFail = Join-Path $standins 'modify.fail'
    $markFail = Join-Path $standins 'mark.fail'
    $tagsFail = Join-Path $standins 'tags.fail'
    $untagFail = Join-Path $standins 'untag.fail'
    $setupFail = Join-Path $standins 'setup.fail'
    $stateFile = Join-Path $standins 'disk-state.json'
    $agentspaceDir = Join-Path $h.UserProfile '.agentspace'
    $hostsFile = Join-Path $agentspaceDir 'hosts.json'
    $utf8 = [Text.UTF8Encoding]::new($false)
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $h.StateDir) | Out-Null
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $h.StateDir 'leases.json')), $utf8.GetBytes('{"version":0,"leases":[]}' + "`n"))
    $hostsText = '{"version":0,"hosts":[{"project":"' + $project + '","platform":"windows/amd64","stack":"' + $stack + '","state":"ready","instance_id":"' + $instance + '","instance_type":"g6.4xlarge"}]}' + "`n"

    $linuxHostsText = '{"version":0,"hosts":[{"project":"' + $project + '","stack":"' + $linuxStack + '","state":"ready","instance_id":"' + $instance + '","instance_type":"m9g.xlarge"}]}' + "`n"

    # A volume of the stand-in: attached to the host's instance, or -Free. An empty letter or name is no such
    # tag, and a figure of 0 is one AWS does not give.
    function New-DkVolume([string]$Id, [string]$Letter, [int]$Size, [switch]$Free, [string]$Name = '', [int]$Iops = 16000, [int]$Mbps = 1000, [string]$NewName = '') {
      @{ id = $Id; letter = $Letter; name = $Name; newName = $NewName; size = $Size; iops = $Iops; throughput = $Mbps; instance = $(if ($Free) { '' } else { $instance }) }
    }
    function Reset-DkLogs {
      foreach ($f in @($awsLog, $wrapperLog, $sshLog, $orderLog, $sshFail, $awsFail, $detachFail, $modifyFail, $markFail, $tagsFail, $untagFail, $setupFail)) {
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $f) -Force }
      }
    }
    # -Linux makes the home and the stand-in those of the project's linux/arm64 host. -Devices are the device
    # names the instance already uses, and -Mods what AWS says of the volume's last change.
    function Reset-Dk([object[]]$Volumes = @(), [switch]$Linux, [string]$Running = 'running', [string[]]$Devices = @('/dev/sda1'), [object[]]$Mods = @()) {
      Reset-DkLogs
      $state = [ordered]@{ project = $project; host = $(if ($Linux) { $project } else { $hostName }); platform = $(if ($Linux) { 'linux/arm64' } else { 'windows/amd64' }); zone = $zone; running = $Running; newId = $volD; volumes = @($Volumes); devices = @($Devices); mods = @($Mods) }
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

    # A rename's three tag calls (docs/operator.md, "disk on a Linux host").
    function Get-DkMark([string]$Name) { return , (Get-DkAws 'create-tags' @('--resources', $volD, '--tags', "Key=agentspace-new-name,Value=$Name")) }
    function Get-DkNameTags([string]$Name) { return , (Get-DkAws 'create-tags' @('--resources', $volD, '--tags', "Key=Name,Value=$project-$Name", "Key=agentspace-name,Value=$Name")) }
    function Get-DkUntag([switch]$NoLetter) {
      $keys = if ($NoLetter) { @('Key=agentspace-new-name') } else { @('Key=agentspace-letter', 'Key=agentspace-new-name') }
      return , (Get-DkAws 'delete-tags' (@('--resources', $volD, '--tags') + $keys))
    }
    $renaming = "Renaming disk D: to $diskName on the host..."
    $renamed = @("Disk D: of '$project' is $diskName now, at /data/$diskName.",
      "Change what still names /data/d: each checkout with linked worktrees ('git worktree repair <path of each>'), the folder of a saved connection, and scripts.")
    $renameLine = "agentspace-operator disk -Host $project -Platform linux/arm64 -Rename D -Name $diskName"
    $tagsRefused = 'agentspace: An error occurred (UnauthorizedOperation) when calling the CreateTags operation: planted'
    $unfinished = "agentspace: The host has disk D: at /data/$diskName now, but AWS still calls it D:. Run '$renameLine' to finish."

    # ---- DK1: the list ----
    Reset-Dk @((New-DkVolume $volE 'E' 64 -Free -Iops 3000 -Mbps 125), (New-DkVolume $volD 'D' 200))
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkDisk
    Add-DkRunProblems $p $r 0 @("D:        200 GiB gp3, 16000 IOPS, 1000 MiB/s ($volD), attached", "E:        64 GiB gp3, 3000 IOPS, 125 MiB/s ($volE), not attached") 'Two disks'
    Add-DkStdoutProblems $p $r @() 'Two disks'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead), (Get-DkKept)) 'Two disks'
    Reset-Dk @()
    $r = Get-DkDisk
    Add-DkRunProblems $p $r 0 @('Disks     none') 'No disk'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead), (Get-DkKept)) 'No disk'
    # Two names and a letter. The disk that was renamed keeps its letter's tag beside its name's.
    $scratch = '9876-scratch-storage'
    Reset-Dk @((New-DkVolume $volE 'E' 200 -Name $diskName), (New-DkVolume $volF '' 64 -Free -Name $scratch -Iops 0 -Mbps 0), (New-DkVolume $volD 'D' 200)) -Linux
    $r = Get-DkLinuxDisk
    $wide = $scratch.Length + 1
    Add-DkRunProblems $p $r 0 @(
      ('D:'.PadRight($wide) + "200 GiB gp3, 16000 IOPS, 1000 MiB/s ($volD), attached"),
      ($scratch.PadRight($wide) + "64 GiB gp3 ($volF), not attached"),
      ($diskName.PadRight($wide) + "200 GiB gp3, 16000 IOPS, 1000 MiB/s ($volE), attached")) 'Names and a letter'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkKept)) 'Names and a letter'
    Write-DkResult "${sec}: DK1 disk lists each disk with its size and speed, letters before names, after both reads, or says Disks none $noPlant" $p

    # ---- DK6: refusals with no AWS call ----
    Reset-Dk @((New-DkVolume $volD 'D' 200))
    $p = [System.Collections.Generic.List[string]]::new()
    $head = @('disk', '-Host', $project, '-Platform', 'windows/amd64')
    $linuxHead = @('disk', '-Host', $project, '-Platform', 'linux/arm64')
    $noIops = 'agentspace: A disk has a size alone, so leave -Iops out.'
    $noMbps = 'agentspace: A disk has a size alone, so leave -Mbps out.'
    $refusals = @(
      @{ Label = 'A letter'; Args = $head + @('-Add', 'C', '-GiB', '64'); Line = "agentspace: -Add MUST be a disk's letter, D, E, F or G, not 'C'." },
      @{ Label = 'A -Confirm'; Args = $head + @('-Remove', 'D', '-Confirm', "${hostName}:E"); Line = "agentspace: -Confirm '${hostName}:E' is not the disk's name, '${hostName}:D'; nothing was removed." },
      @{ Label = 'No -GiB'; Args = $head + @('-Add', 'D'); Line = 'agentspace: disk -Add needs -GiB <n>.' },
      @{ Label = 'No platform'; Args = @('disk', '-Host', $project); Line = 'agentspace: disk needs -Platform linux/arm64, linux/amd64 or windows/amd64.' },
      @{ Label = 'A large Linux disk'; Args = $linuxHead + @('-Add', 'D', '-GiB', '513'); Line = "agentspace: -GiB MUST be from 32 to 512 for disk -Add, not '513'; both limits are agentspace's own." },
      @{ Label = 'A small Linux disk'; Args = $linuxHead + @('-Add', $diskName, '-GiB', '31'); Line = "agentspace: -GiB MUST be from 32 to 512 for disk -Add, not '31'; both limits are agentspace's own." },
      @{ Label = 'A large Windows disk'; Args = $head + @('-Add', 'D', '-GiB', '16385'); Line = "agentspace: -GiB MUST be from 32 to 16384 for disk -Add, not '16385'; both limits are agentspace's own." },
      @{ Label = 'A small Windows disk'; Args = $head + @('-Add', 'D', '-GiB', '31'); Line = "agentspace: -GiB MUST be from 32 to 16384 for disk -Add, not '31'; both limits are agentspace's own." },
      @{ Label = '-DiscardWork with no -Remove'; Args = @('disk', '-Host', $project, '-Platform', 'linux/arm64', '-DiscardWork'); Line = "agentspace: -DiscardWork applies to disk's -Remove alone." },
      @{ Label = '-DiscardWork for Windows'; Args = $head + @('-Remove', 'D', '-Confirm', "${hostName}:D", '-DiscardWork'); Line = 'agentspace: -DiscardWork is not for a windows/amd64 host, whose disks are removed with no look for work.' },
      @{ Label = 'A name for Windows'; Args = $head + @('-Add', $diskName, '-GiB', '64'); Line = "agentspace: -Add MUST be a disk's letter, D, E, F or G, not '$diskName'." },
      @{ Label = 'A wrong letter on Linux'; Args = $linuxHead + @('-Add', 'C', '-GiB', '64'); Line = "agentspace: -Add MUST be a disk's name, not 'C': it MUST be 3 to 40 lower-case letters, digits and single hyphens, of two words or more. $advice" },
      @{ Label = 'A name that says nothing'; Args = $linuxHead + @('-Add', 'data-disk', '-GiB', '64'); Line = "agentspace: -Add MUST be a disk's name, not 'data-disk': it says nothing of what is on the disk, as a number, a single letter or a word such as data, disk or new does not. $advice" },
      @{ Label = '-Iops with -Add'; Args = $head + @('-Add', 'D', '-GiB', '64', '-Iops', '4000'); Line = $noIops },
      @{ Label = '-Mbps with -Add'; Args = $head + @('-Add', 'D', '-GiB', '64', '-Mbps', '250'); Line = $noMbps },
      @{ Label = 'The speed a disk is made at, -Iops first'; Args = $linuxHead + @('-Add', $diskName, '-GiB', '64', '-Iops', '3000', '-Mbps', '125'); Line = $noIops },
      @{ Label = '-Mbps before -Iops'; Args = $linuxHead + @('-Add', $diskName, '-GiB', '64', '-Mbps', '125', '-Iops', '3000'); Line = $noMbps },
      @{ Label = '-iops in lower case'; Args = $head + @('-Add', 'D', '-GiB', '64', '-iops', '4000'); Line = $noIops },
      @{ Label = '-MBPS in capitals'; Args = $head + @('-MBPS', '250', '-Add', 'D', '-GiB', '64'); Line = $noMbps },
      @{ Label = '-Iops with no value'; Args = $head + @('-Add', 'D', '-GiB', '64', '-Iops'); Line = $noIops },
      @{ Label = '-Mbps with no value, before -Add'; Args = $head + @('-Mbps', '-Add', 'D', '-GiB', '64'); Line = $noMbps },
      @{ Label = '-Iops that is no number'; Args = $head + @('-Add', 'D', '-GiB', '64', '-Iops', 'abc'); Line = $noIops },
      @{ Label = '-Iops with -Grow'; Args = $head + @('-Grow', 'D', '-GiB', '10', '-Iops', '4000'); Line = $noIops },
      @{ Label = '-Mbps with no form'; Args = $head + @('-Mbps', '250'); Line = $noMbps },
      @{ Label = '-Iops for another command'; Args = @('status', '-Host', $project, '-Iops', '4000'); Line = $noIops },
      @{ Label = '-Mbps for retire'; Args = @('retire', '-Host', $project, '-Platform', 'windows/amd64', '-Confirm', $hostName, '-Mbps', '250'); Line = $noMbps },
      @{ Label = 'A token beside -Iops'; Args = $head + @('-Add', 'D', '-GiB', '64', '-Iops', '4000', ('gh' + 'p_' + ('a' * 36))); Line = 'agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.' },
      @{ Label = 'A -Confirm of a name'; Args = $linuxHead + @('-Remove', $diskName, '-Confirm', "${project}:agentspace-git"); Line = "agentspace: -Confirm '${project}:agentspace-git' is not the disk's name, '${project}:$diskName'; nothing was removed." })
    foreach ($case in $refusals) {
      $r = Invoke-Dk ([string[]]$case.Args)
      Add-DkRunProblems $p $r 1 @($case.Line) $case.Label
    }
    # A help argument anywhere on the line wins, and the argument after -Iops still counts as its value.
    foreach ($line in @(@('disk', '-Iops', '4000', '-h'), @('disk', '-Mbps', '--help'))) {
      $r = Invoke-Dk ([string[]]$line)
      if ($r.ExitCode -ne 0 -or -not ([string]$r.Stdout).StartsWith('Usage: agentspace-operator disk ', [StringComparison]::Ordinal)) { $p.Add("Help beside $($line[1]): exit $($r.ExitCode), or not the help of disk") }
    }
    if ((Get-DkCallCount) -ne 0) { $p.Add("The runs made $(Get-DkCallCount) AWS calls, not 0") }
    Write-DkResult "${sec}: DK6 disk refuses a wrong letter or name, another disk's -Confirm, a missing or wrong size, no platform, a misplaced -DiscardWork and -Iops or -Mbps anywhere, each with its line and no AWS call (plant dk19-speed-ignored)" $p

    # ---- DK7: retire of a host with a disk ----
    Reset-Dk @((New-DkVolume $volD 'D' 200))
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Dk @('retire', '-Host', $project, '-Platform', 'windows/amd64', '-Confirm', $hostName)
    Add-DkRunProblems $p $r 1 @("agentspace: Host '$hostName' still has disk D: (200 GiB), so it is not retired. Remove it first with 'agentspace-operator disk -Host $project -Platform windows/amd64 -Remove D -Confirm ${hostName}:D'.") 'retire'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead), (Get-DkKept)) 'retire'
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($hostsFile)) -cne [Convert]::ToBase64String($utf8.GetBytes($hostsText))) { $p.Add('hosts.json changed') }
    Write-DkResult "${sec}: DK7a retire of a windows/amd64 host with a disk is refused, naming it and the command, after two AWS calls, with the registry unchanged $noPlant" $p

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
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkKept)) 'retire'
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($hostsFile)) -cne [Convert]::ToBase64String($utf8.GetBytes($linuxHostsText))) { $p.Add('hosts.json changed') }
    Write-DkResult "${sec}: DK7c retire of a linux/arm64 host with a disk is refused, naming it and the command, after two AWS calls, with the registry unchanged $noPlant" $p

    # ---- DK11: -Remove from a stopped Linux host ----
    Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux -Running 'stopped'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D")
    Add-DkRunProblems $p $r 1 @("agentspace: Host '$project' is not running, so nobody can look for work on disk D: and it was not removed. Take a lease, then run this again; or give -DiscardWork to delete it with no look.") 'Remove'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkKept), (Get-DkInstanceCall)) 'Remove'
    Reset-DkLogs
    $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D", '-DiscardWork')
    Add-DkRunProblems $p $r 0 @('Removing disk D: and everything on it...', "Disk D: of '$project' is gone.") 'Remove with -DiscardWork'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
      (Get-DkRead 'linux/arm64'), (Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack),
      (Get-DkAws 'detach-volume' @('--volume-id', $volD)), (Get-DkRead 'linux/arm64'),
      (Get-DkAws 'delete-volume' @('--volume-id', $volD))) 'Remove with -DiscardWork'
    Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() 'Remove with -DiscardWork'
    Write-DkResult "${sec}: DK11 disk -Remove from a stopped Linux host is refused after its two reads, and with -DiscardWork detaches and deletes with no ssh $noPlant" $p

    # ---- DK14 and DK15: AWS's refusals of a change ----
    $fourLine = "agentspace: AWS allows four changes of a disk in 24 hours, and disk D: of '$hostName' has had them, so nothing was changed; run the same command again later. AWS said: An error occurred (VolumeModificationRateExceeded) when calling the ModifyVolume operation: planted"
    $stillLine = "agentspace: AWS is still making its last change of disk D: of '$hostName', which can take hours, so nothing was changed; run the same command again once it has finished."
    $stillGrowLine = "agentspace: AWS is still making its last change of disk D: of '$hostName', which can take hours, so nothing was changed; that change may be this growth, so see the disk's size with 'agentspace-operator disk -Host $project -Platform windows/amd64' once it has finished, before you grow it again."
    Reset-Dk @((New-DkVolume $volD 'D' 200))
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $modifyFail), 'VolumeModificationRateExceeded')
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkDisk @('-Add', 'D', '-GiB', '300')
    Add-DkRunProblems $p $r 1 @("Raising disk D: of '$hostName' from 200 to 300 GiB...", $fourLine) 'A fifth change'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead), (Get-DkChangeRead), (Get-DkChange 300)) 'A fifth change'
    Add-DkSshProblems $p (Get-DkCallList $sshLog) @() 'A fifth change'
    Write-DkResult "${sec}: DK14 disk -Add that AWS refuses as a fifth change in 24 hours says so, with no host's step (plant dk18-modify-sends-speed)" $p

    $making = [ordered]@{ VolumeId = $volD; ModificationState = 'optimizing'; TargetSize = 200; TargetIops = 16000; TargetThroughput = 1000 }
    Reset-Dk @((New-DkVolume $volD 'D' 200)) -Mods @($making)
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkDisk @('-Add', 'D', '-GiB', '300')
    Add-DkRunProblems $p $r 1 @($stillLine) 'A change under way'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead), (Get-DkChangeRead)) 'A change under way'
    Add-DkSshProblems $p (Get-DkCallList $sshLog) @() 'A change under way'
    Write-DkResult "${sec}: DK15a disk -Add while AWS still makes the last change says so, with no change and no host's step $noPlant" $p

    Reset-Dk @((New-DkVolume $volD 'D' 200))
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $modifyFail), 'IncorrectModificationState')
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkDisk @('-Grow', 'D', '-GiB', '100')
    Add-DkRunProblems $p $r 1 @('Growing disk D: from 200 to 300 GiB...', $stillGrowLine) 'A grow refused'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkRead), (Get-DkAws 'modify-volume' @('--volume-id', $volD, '--size', '300'))) 'A grow refused'
    Add-DkSshProblems $p (Get-DkCallList $sshLog) @() 'A grow refused'
    Write-DkResult "${sec}: DK15b disk -Grow that AWS refuses as still making the last change says so, with no host's step $noPlant" $p

    # ---- DK16: a new disk of a Linux host has no letter ----
    Reset-Dk @() -Linux
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkLinuxDisk @('-Add', 'D', '-GiB', '200')
    Add-DkRunProblems $p $r 1 @("agentspace: Host '$project' has no disk D:, and a new disk of a Linux host MUST have a name, not a letter. $advice") 'Add'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkKept), (Get-DkRead 'linux/arm64')) 'Add'
    Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() 'Add'
    Write-DkResult "${sec}: DK16 disk -Add of a letter that a Linux host has no disk of is refused, with no change in AWS and no ssh $noPlant" $p

    # ---- DK19: a rename refused after the two reads ----
    $p = [System.Collections.Generic.List[string]]::new()
    $two = @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'))
    $rename = @('-Rename', 'D', '-Name', $diskName)
    $refused = @(
      @{ Label = 'A taken name'; Volumes = @((New-DkVolume $volD 'D' 200), (New-DkVolume $volE '' 200 -Name $diskName)); Args = $rename
        Line = "agentspace: Host '$project' already has a disk $diskName, so disk D: was not renamed and nothing was changed." },
      @{ Label = 'Neither disk'; Volumes = @((New-DkVolume $volD 'D' 200)); Args = @('-Rename', 'F', '-Name', $diskName)
        Line = "agentspace: Host '$project' has no disk F:, so nothing was renamed." },
      @{ Label = 'A disk not attached'; Volumes = @((New-DkVolume $volD 'D' 200 -Free)); Args = $rename
        Line = "agentspace: Disk D: of '$project' is not attached to it, so it was not renamed; run 'agentspace-operator disk -Host $project -Platform linux/arm64 -Add D -GiB 200' first." },
      @{ Label = 'Another disk marked for the name'; Volumes = @((New-DkVolume $volD 'D' 200), (New-DkVolume $volE 'E' 200 -NewName $diskName)); Args = $rename
        Line = "agentspace: Disk E: of '$project' is being renamed to $diskName, so disk D: was not renamed and nothing was changed." },
      @{ Label = 'A disk marked for a third name'; Volumes = @((New-DkVolume $volD 'D' 200 -NewName 'swimcoach-build-cache')); Args = $rename
        Line = "agentspace: Disk D: of '$project' is being renamed to swimcoach-build-cache, so it was not given another name. Run 'agentspace-operator disk -Host $project -Platform linux/arm64 -Rename D -Name swimcoach-build-cache' first, then rename it again." })
    foreach ($case in $refused) {
      Reset-Dk $case.Volumes -Linux
      $r = Get-DkLinuxDisk ([string[]]$case.Args)
      Add-DkRunProblems $p $r 1 @($case.Line) $case.Label
      Add-DkCallProblems $p (Get-DkCallList $awsLog) $two $case.Label
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() $case.Label
    }
    # With no mark, a letter's tag beside the name is nobody's rename.
    foreach ($letter in @('', 'D')) {
      $label = if ($letter) { 'A rename done already, its letter left' } else { 'A rename done already' }
      Reset-Dk @((New-DkVolume $volD $letter 200 -Name $diskName)) -Linux
      $r = Get-DkLinuxDisk $rename
      Add-DkRunProblems $p $r 0 @("Host '$project' has no disk D: and has a disk $diskName already; there is nothing to rename.") $label
      Add-DkCallProblems $p (Get-DkCallList $awsLog) $two $label
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() $label
    }
    Write-DkResult "${sec}: DK19 disk -Rename of a taken name, of no disk, of a disk not attached, onto another's mark or of a disk marked for a third name is refused after the inventory reads, with no ssh and no change, and one done already says so $noPlant" $p

    # ---- DK21: the command line's refusals of a rename ----
    Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
    $p = [System.Collections.Generic.List[string]]::new()
    $linuxHead = @('disk', '-Host', $project, '-Platform', 'linux/arm64')
    $head = @('disk', '-Host', $project, '-Platform', 'windows/amd64')
    $form = "it MUST be 3 to 40 lower-case letters, digits and single hyphens, of two words or more. $advice"
    $refusals = @(
      @{ Label = '-Rename with -Add'; Args = $linuxHead + @('-Add', $diskName, '-GiB', '64', '-Rename', 'D', '-Name', $diskName); Line = 'agentspace: disk takes one of -Add, -Grow, -Rename and -Remove.' },
      @{ Label = '-Name alone'; Args = $linuxHead + @('-Name', $diskName); Line = "agentspace: -Name applies to disk's -Rename alone." },
      @{ Label = 'A rename on Windows'; Args = $head + @('-Rename', 'D', '-Name', $diskName); Line = 'agentspace: -Rename is not for a windows/amd64 host, whose disks have letters.' },
      @{ Label = 'No -Name'; Args = $linuxHead + @('-Rename', 'D'); Line = 'agentspace: disk -Rename needs -Name <new name>.' },
      @{ Label = 'A wrong old letter'; Args = $linuxHead + @('-Rename', 'C', '-Name', $diskName); Line = "agentspace: -Rename MUST be a disk's name, not 'C': $form" },
      @{ Label = 'A letter as the new name'; Args = $linuxHead + @('-Rename', 'D', '-Name', 'E'); Line = "agentspace: -Name MUST be a disk's name, not 'E': $form" },
      @{ Label = 'A new name that says nothing'; Args = $linuxHead + @('-Rename', 'D', '-Name', 'data-disk'); Line = "agentspace: -Name MUST be a disk's name, not 'data-disk': it says nothing of what is on the disk, as a number, a single letter or a word such as data, disk or new does not. $advice" },
      @{ Label = 'The same name'; Args = $linuxHead + @('-Rename', $diskName, '-Name', $diskName); Line = "agentspace: Disk $diskName already has that name, so nothing was changed." },
      @{ Label = '-GiB with -Rename'; Args = $linuxHead + @('-Rename', 'D', '-Name', $diskName, '-GiB', '64'); Line = "agentspace: -GiB applies to disk's -Add and -Grow alone." },
      @{ Label = '-Iops with -Rename'; Args = $linuxHead + @('-Rename', 'D', '-Name', $diskName, '-Iops', '4000'); Line = 'agentspace: A disk has a size alone, so leave -Iops out.' },
      @{ Label = '-Mbps with -Rename'; Args = $linuxHead + @('-Rename', 'D', '-Name', $diskName, '-Mbps', '250'); Line = 'agentspace: A disk has a size alone, so leave -Mbps out.' },
      @{ Label = '-Confirm with -Rename'; Args = $linuxHead + @('-Rename', 'D', '-Name', $diskName, '-Confirm', "${project}:D"); Line = "agentspace: -Confirm applies to disk's -Remove alone." },
      @{ Label = '-DiscardWork with -Rename'; Args = $linuxHead + @('-Rename', 'D', '-Name', $diskName, '-DiscardWork'); Line = "agentspace: -DiscardWork applies to disk's -Remove alone." },
      @{ Label = '-Rename for another command'; Args = @('status', '-Host', $project, '-Rename', 'D'); Line = 'agentspace: -Rename does not apply to status.' },
      @{ Label = '-Name for another command'; Args = @('status', '-Host', $project, '-Name', $diskName); Line = 'agentspace: -Name does not apply to status.' })
    foreach ($case in $refusals) {
      $r = Invoke-Dk ([string[]]$case.Args)
      Add-DkRunProblems $p $r 1 @($case.Line) $case.Label
    }
    if ((Get-DkCallCount) -ne 0) { $p.Add("The runs made $(Get-DkCallCount) AWS calls, not 0") }
    Write-DkResult "${sec}: DK21 disk -Rename and -Name are refused with another form, for Windows, alone, with a wrong or same name, with a size, speed, -Confirm or -DiscardWork and for another command, each with its line and no AWS call (plant dk19-speed-ignored)" $p

    # ---- DK23: a mark that AWS refuses ----
    Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $markFail), '1')
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Get-DkLinuxDisk $rename
    Add-DkRunProblems $p $r 1 @($tagsRefused) 'A mark refused'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkMark $diskName)) 'A mark refused'
    Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() 'A mark refused'
    Write-DkResult "${sec}: DK23 disk -Rename whose mark AWS refuses says why, and the host is not asked $noPlant" $p

    # ---- DK24: a rename that the host has done, with tags left to take away ----
    $p = [System.Collections.Generic.List[string]]::new()
    Reset-Dk @((New-DkVolume $volD 'D' 200 -Name $diskName -NewName $diskName)) -Linux
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $untagFail), '1')
    $r = Get-DkLinuxDisk $rename
    Add-DkRunProblems $p $r 1 @('agentspace: An error occurred (UnauthorizedOperation) when calling the DeleteTags operation: planted',
      "agentspace: Disk D: of '$project' is $diskName now, but the rename's old tags are still on it in AWS. Run '$renameLine' to finish.") 'The letter tag refused'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkUntag)) 'The letter tag refused'
    Reset-DkLogs
    $r = Get-DkLinuxDisk $rename
    Add-DkRunProblems $p $r 0 $renamed 'The same command'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkUntag)) 'The same command'
    Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() 'The same command'
    # A name to a name, with the mark left: there is no letter's tag to take.
    $scratch = '9876-scratch-storage'
    Reset-Dk @((New-DkVolume $volD '' 200 -Name $diskName -NewName $diskName)) -Linux
    $r = Get-DkLinuxDisk @('-Rename', $scratch, '-Name', $diskName)
    Add-DkRunProblems $p $r 0 @("Disk $scratch of '$project' is $diskName now, at /data/$diskName.",
      "Change what still names /data/${scratch}: each checkout with linked worktrees ('git worktree repair <path of each>'), the folder of a saved connection, and scripts.") 'A mark left'
    Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkUntag -NoLetter)) 'A mark left'
    Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @() 'A mark left'
    Write-DkResult "${sec}: DK24 disk -Rename of a disk that AWS calls by the new name already takes the letter's tag and the mark away, with no ssh, and a refusal of that says how to finish $noPlant" $p

    # ---- The cases that sign for the host ----
    $signedNames = @(
      "${sec}: DK2 disk -Add from nothing makes a disk at 3,000 IOPS and 125 MiB/s, attaches it and sets it up, in order (plant dk17-create-old-speed)",
      "${sec}: DK3 disk -Add whose host step failed is finished by the same command, with no second volume (plant dk5-second-volume)",
      "${sec}: DK4 disk -Grow changes the volume to the total and has the host grow its file system to it $noPlant",
      "${sec}: DK5a disk -Remove from a running host has the host release it, then detaches it, then deletes it $noPlant",
      "${sec}: DK5b disk -Remove whose release failed makes neither a detach nor a delete $noPlant",
      "${sec}: DK8 disk -Add of a name asks the Linux host first, makes the disk at 3,000 IOPS and 125 MiB/s, attaches it at the first free device and sets it up by name (plants dk8-windows-device, dk12-no-host-check, dk17-create-old-speed)",
      "${sec}: DK9a disk -Remove whose Linux release failed makes neither a detach nor a delete (plant dk9-release-unheeded)",
      "${sec}: DK10 disk -Remove that fails after the Linux host let go says how to finish it (plant dk10-finish-without-discard)",
      "${sec}: DK9b disk -Remove of a name releases it by name, and a failed release makes no detach (plant dk9-release-unheeded)",
      "${sec}: DK12 disk -Add of more than a disk has raises it by its size alone, whatever its speed, then has the host grow to the new size (plants dk11-old-size-to-host, dk18-modify-sends-speed)",
      "${sec}: DK13 disk -Add of no more than a disk has, a faster or slower one, leaves it, and still runs the host's step $noPlant",
      "${sec}: DK17 disk -Rename of a letter marks the volume, has the Linux host rename it, then tags it, in order (plant dk14-no-mark)",
      "${sec}: DK18 disk -Rename that the host refuses leaves the volume's names as they were (plant dk13-rename-unheeded)",
      "${sec}: DK20 disk -Rename whose tags AWS refused after the host's step is finished by the same command $noPlant",
      "${sec}: DK22 disk -Add of the new name after such a run takes the same volume, makes no other, finishes the tags and only then raises it (plants dk12-no-host-check, dk15-second-volume-for-a-mark, dk18-modify-sends-speed)",
      "${sec}: DK25 disk -Add of the new name that the host refuses to set up changes no size and no tag (plants dk12-no-host-check, dk16-marked-unheeded)")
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
        (Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead),
        (Get-DkAws 'create-volume' @('--availability-zone', $zone, '--volume-type', 'gp3', '--size', '200', '--iops', '3000', '--throughput', '125', '--encrypted', '--tag-specifications', $tags)),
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
      Add-DkRunProblems $p $r 0 @("Disk D: of '$hostName' already has 200 GiB, at least what was asked, so it was left as it is.", 'Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") 'The second add'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead)) 'The second add'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 200 $volD") 'The second add'
      Write-DkResult $signedNames[1] $p

      # ---- DK4: -Grow ----
      Reset-Dk @((New-DkVolume $volD 'D' 200))
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Grow', 'D', '-GiB', '100')
      Add-DkRunProblems $p $r 0 @('Growing disk D: from 200 to 300 GiB...', 'Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") 'Grow'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkRead), (Get-DkAws 'modify-volume' @('--volume-id', $volD, '--size', '300'))) 'Grow'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 300 $volD") 'Grow'
      Write-DkResult $signedNames[2] $p

      # ---- DK5: -Remove from a running host ----
      Reset-Dk @((New-DkVolume $volD 'D' 200))
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Remove', 'D', '-Confirm', "${hostName}:D")
      Add-DkRunProblems $p $r 0 @('Removing disk D: and everything on it...', "Disk D: of '$hostName' is gone.") 'Remove'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
        (Get-DkRead), (Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall),
        (Get-DkAws 'detach-volume' @('--volume-id', $volD)), (Get-DkRead),
        (Get-DkAws 'delete-volume' @('--volume-id', $volD))) 'Remove'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("release $volD") 'Remove'
      if (((Get-DkOrder) -join ',') -cne 'aws describe-volumes,aws describe-snapshots,aws describe-instances,aws describe-stacks,ssh release,aws detach-volume,aws describe-volumes,aws delete-volume') { $p.Add('Remove: the release did not come between the read of the instance and the detach') }
      Write-DkResult $signedNames[3] $p

      Reset-Dk @((New-DkVolume $volD 'D' 200))
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkDisk @('-Remove', 'D', '-Confirm', "${hostName}:D")
      Add-DkRunProblems $p $r 1 @("The stand-in's host did not do it.", 'agentspace: The host did not let go of disk D:, so it was not removed. Stop the host with down, then run this again.') 'Remove, refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead), (Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall)) 'Remove, refused'
      Write-DkResult $signedNames[4] $p

      # ---- DK8: -Add of a name from nothing to a Linux host ----
      # The instance already uses sdf, under the name Xen gives it, and sdg, so the first free one is sdh.
      Reset-Dk @() -Linux -Devices @('/dev/sda1', 'xvdf', '/dev/sdg')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Add', $diskName, '-GiB', '200')
      Add-DkRunProblems $p $r 0 @("Making disk $diskName of 200 GiB for '$project'...", "Attaching disk $diskName...", "Setting disk $diskName up on the host...", "Disk $diskName is ready on '$project'.") 'Add'
      Add-DkStdoutProblems $p $r @("/data/${diskName}: 196.7 GiB, 186.6 GiB free") 'Add'
      $tags = "ResourceType=volume,Tags=[{Key=Name,Value=$project-$diskName},{Key=agentspace-project,Value=$project},{Key=agentspace-platform,Value=linux/arm64},{Key=agentspace-name,Value=$diskName}]"
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @(
        (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkKept), (Get-DkRead 'linux/arm64'),
        (Get-DkAws 'create-volume' @('--availability-zone', $zone, '--volume-type', 'gp3', '--size', '200', '--iops', '3000', '--throughput', '125', '--encrypted', '--tag-specifications', $tags)),
        (Get-DkRead 'linux/arm64'),
        (Get-DkAws 'attach-volume' @('--volume-id', $volD, '--instance-id', $instance, '--device', '/dev/sdh')),
        (Get-DkRead 'linux/arm64')) 'Add'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("check --name $diskName", "set-up --volume $volD --name $diskName --gib 200") 'Add'
      if (((Get-DkOrder) -join ',') -cne 'aws describe-instances,aws describe-stacks,aws describe-snapshots,aws describe-volumes,ssh check,aws create-volume,aws describe-volumes,aws attach-volume,aws describe-volumes,ssh setup') { $p.Add('Add: the check did not come between the read of the disks and the making of the volume') }
      Write-DkResult $signedNames[5] $p

      # ---- DK9a: a Linux release that fails ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D")
      Add-DkRunProblems $p $r 1 @("The stand-in's host did not do it.", 'agentspace: The host did not let go of disk D:, so it was not removed. The lines above say why.') 'Remove, refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack)) 'Remove, refused'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("release --volume $volD --letter D") 'Remove, refused'
      Write-DkResult $signedNames[6] $p

      # ---- DK10: a detach that fails after the Linux host let go ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $detachFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Remove', 'D', '-Confirm', "${project}:D")
      Add-DkRunProblems $p $r 1 @('Removing disk D: and everything on it...', 'agentspace: An error occurred (IncorrectState) when calling the DetachVolume operation: planted', "agentspace: The host found no work in git that is only on disk D: of '$project', and let go of it, but it is not deleted. Finish with 'agentspace-operator disk -Host $project -Platform linux/arm64 -Remove D -Confirm ${project}:D -DiscardWork'.") 'Remove, detach refused'
      Add-DkStdoutProblems $p $r @('/data/d is let go of.') 'Remove, detach refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkAws 'detach-volume' @('--volume-id', $volD))) 'Remove, detach refused'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("release --volume $volD --letter D") 'Remove, detach refused'
      Write-DkResult $signedNames[7] $p

      # ---- DK9b: the release of a disk with a name ----
      Reset-Dk @((New-DkVolume $volD '' 200 -Name $diskName)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Remove', $diskName, '-Confirm', "${project}:$diskName")
      Add-DkRunProblems $p $r 1 @("The stand-in's host did not do it.", "agentspace: The host did not let go of disk $diskName, so it was not removed. The lines above say why.") 'Remove, refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkRead 'linux/arm64'), (Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack)) 'Remove, refused'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("release --volume $volD --name $diskName") 'Remove, refused'
      Write-DkResult $signedNames[8] $p

      # ---- DK12: -Add of more than the disk has ----
      # A faster disk, as one made before v1.17 is, a slower one, and one AWS gives no speed for: each is raised by
      # its size alone, and keeps its speed.
      $p = [System.Collections.Generic.List[string]]::new()
      foreach ($c in @(@{ Label = 'A faster disk'; Iops = 16000; Mbps = 1000 }, @{ Label = 'A slower disk'; Iops = 3000; Mbps = 125 }, @{ Label = 'A disk with no speed'; Iops = 0; Mbps = 0 })) {
        Reset-Dk @((New-DkVolume $volD 'D' 200 -Iops $c.Iops -Mbps $c.Mbps))
        $r = Get-DkDisk @('-Add', 'D', '-GiB', '300')
        Add-DkRunProblems $p $r 0 @("Raising disk D: of '$hostName' from 200 to 300 GiB...", 'Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") $c.Label
        Add-DkStdoutProblems $p $r @($hostLine) $c.Label
        Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead), (Get-DkChangeRead), (Get-DkChange 300)) $c.Label
        Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 300 $volD") $c.Label
        if (((Get-DkOrder) -join ',') -cne 'aws describe-instances,aws describe-stacks,aws describe-snapshots,aws describe-volumes,aws describe-volumes-modifications,aws modify-volume,ssh setup') { $p.Add("$($c.Label): the host step did not come after the change") }
      }
      Write-DkResult $signedNames[9] $p

      # ---- DK13: -Add of no more than the disk has ----
      $p = [System.Collections.Generic.List[string]]::new()
      foreach ($c in @(
          @{ Label = 'A larger, faster disk'; Size = 300; Iops = 16000; Mbps = 1000 }
          @{ Label = 'A slower disk of the size asked'; Size = 200; Iops = 3000; Mbps = 125 }
          @{ Label = 'A disk with no speed'; Size = 200; Iops = 0; Mbps = 0 })) {
        Reset-Dk @((New-DkVolume $volD 'D' $c.Size -Iops $c.Iops -Mbps $c.Mbps))
        $r = Get-DkDisk @('-Add', 'D', '-GiB', '200')
        Add-DkRunProblems $p $r 0 @("Disk D: of '$hostName' already has $($c.Size) GiB, at least what was asked, so it was left as it is.", 'Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") $c.Label
        Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead)) $c.Label
        Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D $($c.Size) $volD") $c.Label
      }
      # A change that AWS still makes is judged by the size it gives alone: at least the GiB asked is enough, and
      # no other change is made.
      $growing = [ordered]@{ VolumeId = $volD; ModificationState = 'optimizing'; TargetSize = 300; TargetIops = 3000; TargetThroughput = 125 }
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Mods @($growing)
      $r = Get-DkDisk @('-Add', 'D', '-GiB', '300')
      Add-DkRunProblems $p $r 0 @('Setting disk D: up on the host...', "Disk D: is ready on '$hostName'.") 'A change that gives the size'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall), (Get-DkKept), (Get-DkRead), (Get-DkChangeRead)) 'A change that gives the size'
      Add-DkSshProblems $p (Get-DkCallList $sshLog) @("setup D 300 $volD") 'A change that gives the size'
      Write-DkResult $signedNames[10] $p

      $renameCalls = @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkMark $diskName), (Get-DkNameTags $diskName), (Get-DkUntag))
      $renameStep = @("rename --volume $volD --to $diskName")
      $hostRenamed = "/data/${diskName}: 196.7 GiB, 186.6 GiB free"

      # ---- DK17: a letter renamed ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk $rename
      Add-DkRunProblems $p $r 0 (@($renaming) + $renamed) 'Rename'
      Add-DkStdoutProblems $p $r @($hostRenamed) 'Rename'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) $renameCalls 'Rename'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) $renameStep 'Rename'
      if (((Get-DkOrder) -join ',') -cne 'aws describe-snapshots,aws describe-instances,aws describe-stacks,aws describe-volumes,aws create-tags,ssh rename,aws create-tags,aws delete-tags') { $p.Add('Rename: the mark, the host step and the tags did not come in their order') }
      Write-DkResult $signedNames[11] $p

      # ---- DK18: a host that refuses ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $sshFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk $rename
      Add-DkRunProblems $p $r 1 @($renaming, "The stand-in's host did not do it.", 'agentspace: The host did not rename disk D:, so it is still called that. The lines above say why; running the same command again goes on from there.') 'Rename, refused'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkMark $diskName)) 'Rename, refused'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) $renameStep 'Rename, refused'
      Write-DkResult $signedNames[12] $p

      # ---- DK20: the tags refused after the host's step, then the same command ----
      Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $tagsFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk $rename
      Add-DkRunProblems $p $r 1 @($renaming, $tagsRefused, $unfinished) 'The first rename'
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkMark $diskName), (Get-DkNameTags $diskName)) 'The first rename'
      Reset-DkLogs
      $r = Get-DkLinuxDisk $rename
      Add-DkRunProblems $p $r 0 (@($renaming) + $renamed) 'The second rename'
      # The volume has its mark already, so it is not marked again.
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkKept), (Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkRead 'linux/arm64'), (Get-DkNameTags $diskName), (Get-DkUntag)) 'The second rename'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) $renameStep 'The second rename'
      Write-DkResult $signedNames[13] $p

      # ---- DK22: the tags refused after the host's step, then -Add of the new name ----
      # The host sets the disk up by its new name at the size it has, the tags are finished, and only then is it
      # raised, when more is asked; then it is set up again, as every add does.
      $p = [System.Collections.Generic.List[string]]::new()
      $asked = "Disk D: of '$project' is being renamed to $diskName, so it is the one that was asked for."
      foreach ($gib in @(200, 300)) {
        $label = "The add of $gib GiB"
        Reset-Dk @((New-DkVolume $volD 'D' 200)) -Linux
        [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $tagsFail), '1')
        $r = Get-DkLinuxDisk $rename
        Add-DkRunProblems $p $r 1 @($renaming, $tagsRefused, $unfinished) 'The rename'
        Reset-DkLogs
        $r = Get-DkLinuxDisk @('-Add', $diskName, '-GiB', "$gib")
        if ($r.ExitCode -ne 0) { $p.Add("${label}: exit $($r.ExitCode), not 0") }
        $said = Get-DkLines $r.Stderr
        if ($said.Count -lt 1 -or $said[0] -cne $asked) { $p.Add("${label}: does not say first that the disk being renamed is the one asked for") }
        $calls = @((Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkKept), (Get-DkRead 'linux/arm64'), (Get-DkNameTags $diskName), (Get-DkUntag))
        $order = 'aws describe-instances,aws describe-stacks,aws describe-snapshots,aws describe-volumes,ssh check,ssh setup,aws create-tags,aws delete-tags,ssh setup'
        if ($gib -gt 200) {
          $calls += @((Get-DkChangeRead), (Get-DkChange $gib))
          $order = 'aws describe-instances,aws describe-stacks,aws describe-snapshots,aws describe-volumes,ssh check,ssh setup,aws create-tags,aws delete-tags,aws describe-volumes-modifications,aws modify-volume,ssh setup'
        }
        Add-DkCallProblems $p (Get-DkCallList $awsLog) $calls $label
        Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("check --name $diskName", "set-up --volume $volD --name $diskName --gib 200", "set-up --volume $volD --name $diskName --gib $gib") $label
        if (((Get-DkOrder) -join ',') -cne $order) { $p.Add("${label}: the set-up, the tags and the raise did not come in their order") }
      }
      Write-DkResult $signedNames[14] $p

      # ---- DK25: a host that refuses that first set-up ----
      Reset-Dk @((New-DkVolume $volD 'D' 200 -NewName $diskName)) -Linux
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path $setupFail), '1')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Get-DkLinuxDisk @('-Add', $diskName, '-GiB', '300')
      if ($r.ExitCode -ne 1) { $p.Add("The add: exit $($r.ExitCode), not 1") }
      $said = Get-DkLines $r.Stderr
      $refusal = "agentspace: The host did not take disk D: of '$project' as $diskName, so its rename is not finished and its size was not changed. The line above says why. Run '$renameLine' first."
      if ($said.Count -lt 3 -or $said[0] -cne $asked -or $said[-2] -cne "The stand-in's host did not do it." -or $said[-1] -cne $refusal) { $p.Add("The add: stderr is not the disk's line, the host's and the refusal") }
      Add-DkCallProblems $p (Get-DkCallList $awsLog) @((Get-DkInstanceCall), (Get-DkStackCall $linuxStack), (Get-DkKept), (Get-DkRead 'linux/arm64')) 'The add'
      Add-DkLinuxSshProblems $p (Get-DkCallList $sshLog) @("check --name $diskName", "set-up --volume $volD --name $diskName --gib 200") 'The add'
      Write-DkResult $signedNames[15] $p
    }
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-disk.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
