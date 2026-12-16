#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `agentspace-operator down -Unleased` (docs/operator.md, "down", "Command line",
# "Messages", "Calls by command"; docs/driver.md, "The last release's stop"; docs/state.md, "The order of the
# locks" and "The release log"; D153 F3, D158 U4 and U5 and D175 K14; docs/conformance.md, "v1.05-T02-S01's cases and
# plants", cases J8 to J13, and "v1.08-T02-S04's cases and plants", cases J14 to J22). Cards #0430 (E1.05-T02-S01) and
# #0478 (E1.08-T02-S04). The lease CLI's half, J1 to J7, is conformance/lease-cli/test-release-stop.ps1.
#
# What it does: it runs the operator in a throwaway home with a stand-in for `aws` that logs every call and,
# with each call, whether the host's provision.lock and the lease state lock were held when the call arrived
# (conformance/operator/host-commands-common.ps1), with a host registry and a lease state file that the case
# seeds. It judges the calls, stderr, the exit code, stdout, the registry's bytes, the lease state file's bytes
# and what was written for a host: a stop that is made writes no alias, signs no certificate and makes no ssh
# config, and leaves only the host's folder and its provision.lock, which the command holds. From J14 on it
# judges release.log in the case's state folder too, by its bytes: the one line a run adds as it ends. A build
# older than E1.08-T02-S04's fails J14 to J19, since it writes no such line.
#
# Cases (the IDs are the spec's, in each result's name):
#   J8   With no live lease of the project on the host's platform, `down -Host <project> -Unleased` stops the
#        host as `down` does, on each of the three platforms and beside each kind of lease that does not
#        hold it: it asks the one stop, prints `Stopping <id>.`, holds the host's provision.lock and not the
#        lease state lock at the call, writes no alias and signs no certificate, and changes neither the
#        registry nor the lease state file. `-Quiet` prints nothing; `-unleased` is read in any case.
#   J9   With a live `pending` or `ready` lease of the project on the platform it stops nothing: exit 0, one
#        line on stderr, no AWS call, nothing written, the registry and the lease state file as they were.
#        The line is printed under `-Quiet` too.
#   J10  A provision.lock held by another program stops nothing, before the lease state file is read: exit
#        0 and one line, with a live lease, with none and with the lease state file missing.
#   J11  A lease state file that is missing or not valid stops nothing and fails the command, exit 1, with
#        the guard's message; a missing one leaves no state folder and no lease state lock behind.
#   J12  A stop that AWS refuses fails the command with the AWS CLI's text and signs nothing; plain `down`
#        beside a live lease still stops and signs, as it did.
#   J13  The command line: `-Unleased` with `-All`, without `-Host`, and with any command but `down`, each
#        refused with its own line before any call.
#   In J14 to J20 every run's exit code, stdout, stderr and calls are what they were before the line existed, and the
#   line is `<UTC time> host=<host name> <text>`, with one LF at its end, no CR and no byte order mark:
#   J14  A stop EC2 accepted adds `stop accepted`, on each of the three platforms by the host's own name, and with
#        -Quiet, as a release runs it, after the `stop asked` line that is there.
#   J15  A live lease adds `stop not made reason=<why>`, `<why>` being the stderr line's own words.
#   J16  A held provision.lock adds the same, with its own words.
#   J17  A stop AWS refuses adds `stop failed reason=<message>`: an expired sign-in, a refusal, and a refusal of two
#        lines, which the line holds as one.
#   J18  A lease state file that is not valid, or is missing in a folder that is there, adds `stop failed` with the
#        command's own message.
#   J19  A host with no record, and a host registry that is not valid, add `stop failed` with the command's message.
#   J20  With release.log a folder, the stop is still made, a stop not made still says so, and nothing is written.
#   J21  A missing state folder is not made for the line.
#   J22  Plain `down`, `down -All` and a usage error of `-Unleased` write no line.
#
# Each case carries its plant tag in the form scripts\plant-verdict.ps1 reads, `(plant <id>-<name>)`,
# `(plants <id>-<name>, <id>-<name>)` or `(no plant: <why>)`, each tag under 32 characters. The plants are one
# edit under crates\ each, made by conformance\lease-cli\plants\make-stop-plants.ps1 in a `git archive`
# extraction and never in a worktree; their table is in conformance\lease-cli\plants\README.md, "The v1.05 stop
# plants":
#   su1-dispatch-ignored      `-Unleased` is read and ignored: `down` stops as plain `down` does and signs.
#   su2-held-stops            A held provision.lock stops the host all the same.
#   su3-live-never            A live lease of the project on the platform stops nothing no more.
#   su4-leaselock-held        The lease state lock is held across the call to AWS.
#   su5-runlock-dropped       The provision.lock is let go at once, not held until AWS has answered.
#   su6-signs-after           The stop writes an alias and signs a certificate after it.
#   su7-line-quiet            The line of a stop not made is hidden by `-Quiet`.
#   su8-platform-arm64        A live lease is judged on linux/arm64, whatever the host's platform.
#   su9-exists-other          A missing lease state file is not checked before the lock, so its lock and folder
#                             are made.
#   su10-unreadable-none      A lease state file that cannot be read is read as no leases.
#   su11-all-accepted         `-Unleased` is accepted with `-All`.
#   su12-any-command          `-Unleased` is accepted by every command.
#   su13-no-host-ok           `-Unleased` is accepted without `-Host`.
#   su14-no-record-ok         `-Unleased` of a host with no record succeeds and says nothing.
# And the plants of the line, patches of conformance\operator\plants\patches, whose table is in
# conformance\operator\plants\README.md, "The v1.08 stop line plants":
#   ul1-accepted-unlogged     An accepted stop adds no line.
#   ul2-live-accepted         A live lease is logged as an accepted stop.
#   ul3-held-accepted         A held provision.lock is logged as an accepted stop.
#   ul4-aws-unlogged          A failure of the call to AWS adds no line.
#   ul5-leases-unlogged       A lease state file that cannot be read adds no line.
#   ul6-log-fails             A release.log that cannot be written fails the command.
#   ul7-folder-made           A missing state folder is made for the line.
#   ul8-prefix-kept           A failure's message keeps its `agentspace: ` prefix in the line.
#   ul9-plain-down-line       Plain `down` adds a line too.
#   ul10-no-record-unlogged   A failure before the host's record is found adds no line.
#   ul11-project-name         The line names the project, not the host, off linux/arm64.
#   ul12-breaks-kept          A message's line breaks reach the line.
#
# NOT SHOWN HERE: a lease made while the stop's AWS call is in flight (U5 b) cannot be made by a stand-in that
# answers at once, so the operator crate's test of it (`ProbeAws`), and J7 of the lease CLI's file, which holds
# the host's provision.lock as the stop does, show it; a lock that cannot be taken at all, and a lease state lock
# held for its whole 30 seconds, whose `stop failed` lines the crate's tests and the one writer of the line show.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes
# every AWS credential. Before any program that can reach AWS starts, the check confirms under the same
# environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports
# SKIPPED, running nothing, if it does not. Every instance ID is made up, every write and delete calls
# Assert-ConformancePath at the call, and a failure reason never quotes a program's output: it names the line
# of the spec's text that differs.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-down-unleased.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (Exit-ConformanceRun,
# the file's last line, so that a failure reaches the lane).
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')

$ErrorActionPreference = 'Stop'

# ---- The spec's texts, copied from docs/operator.md and never from a run ----

function Get-JuMsgBusy([string]$HostName) { "agentspace: down -Unleased stopped nothing: a provisioning run or deploy for '$HostName' is running." }
function Get-JuMsgLive([string]$Project, [string]$Platform) { "agentspace: down -Unleased stopped nothing: project '$Project' has a live lease on $Platform." }
$script:JuMsgApplies = 'agentspace: -Unleased applies to down alone.'
$script:JuMsgAndAll = 'agentspace: -Unleased and -All cannot be given together.'
$script:JuMsgNeedsHost = 'agentspace: down -Unleased needs -Host <project>.'
$script:JuMsgMissing = '^agentspace: The lease state file .+\\leases\.json cannot be read: the file does not exist\.$'
$script:JuMsgBad = '^agentspace: The lease state file .+\\leases\.json cannot be read: .+\.$'
$script:JuMsgSignIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$script:JuMsgBadHosts = '^agentspace: The host registry .+\\hosts\.json cannot be read: .+\.$'
function Get-JuMsgNoHost([string]$Project) { "agentspace: Project '$Project' has no host; provision -Host $Project makes one." }
# What the AWS CLI prints with no sign-in, as the other files' stand-ins answer it.
$script:JuNoSignIn = 'Unable to locate credentials. You can configure credentials by running "aws login".'
$script:JuStopRefused = 'An error occurred (UnauthorizedOperation) when calling the StopInstances operation: You are not authorized to perform this operation.'

# ---- The world a case seeds ----

# The host's registry, its AWS answers and its lease state file. The target is the project's host on $Platform; with
# it are swimcoach's host and another project's. $Leases are lease records as text; with no -NoLeaseFile the file is
# written even when it holds none. -LeasesText, when it is given, is the file's whole text, the empty text included.
# Whether it was given MUST be read from $PSBoundParameters: a [string] parameter turns $null into '', so a test of
# $null against it is always true, and every case would write an empty file (the Windows runner's 24 failures at
# 2615231).
function Initialize-JuWorld {
  param([string]$Platform = 'linux/arm64', [string[]]$Leases = @(), [switch]$NoLeaseFile, [string]$LeasesText)
  $fx = $script:Fx
  Set-HostsRecords @((New-BoxRecord), (New-PfRecord -Project 'agentspace' -Platform $Platform -InstanceId $script:IdA), (New-PfRecord -Project 'bravo' -InstanceId $script:IdC))
  Set-AwsScenario ((Get-HealthyAnswers -Id $script:IdA) + (Get-HealthyAnswers -Id $script:IdBox))
  Remove-HomePath $fx.H.StateDir
  if ($PSBoundParameters.ContainsKey('LeasesText')) {
    New-HomeFolder $fx.H.StateDir
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path $fx.H.StateDir 'leases.json')), [Text.UTF8Encoding]::new($false).GetBytes($LeasesText))
  } elseif (-not $NoLeaseFile) { Set-PfLeases $Leases }
  $script:JuHostsBefore = Get-FileBytesOrNull $fx.HostsFile
  $script:JuLeasesBefore = Get-FileBytesOrNull (Join-Path $fx.H.StateDir 'leases.json')
}
function Get-JuLeasesPath { Join-Path $script:Fx.H.StateDir 'leases.json' }

# The problems with what a run left: the registry and the lease state file as they were, and, for a stop that was not
# made or was made, nothing signed, the host's folder and its provision.lock alone.
function Get-JuLeftProblems {
  param([Parameter(Mandatory)][string]$HostName)
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) $script:JuHostsBefore)) { $p.Add('hosts.json was changed') }
  if ($null -ne $script:JuLeasesBefore -and -not (Test-SameBytes (Get-FileBytesOrNull (Get-JuLeasesPath)) $script:JuLeasesBefore)) { $p.Add('The lease state file was changed') }
  foreach ($x in (Get-NothingSignedProblems -ProvisionLockOf $HostName)) { $p.Add($x) }
  return $p.ToArray()
}
# The problems with the one stop request of a command that stops the host: the host's provision.lock was held when
# the call arrived, and the lease state lock was not (U4: it is let go before any call to AWS).
function Get-JuLockProblems {
  param([Parameter(Mandatory)][string]$HostName)
  $p = [System.Collections.Generic.List[string]]::new()
  $calls = @(Get-AwsCalls)
  if ($calls.Count -lt 1) { $p.Add('There is no AWS call to look at'); return $p.ToArray() }
  if (@($calls[0].plHeld) -cnotcontains $HostName) { $p.Add("The host's provision.lock was not held when the stop was requested") }
  if ($calls[0].llHeld) { $p.Add('The lease state lock was held when the stop was requested') }
  return $p.ToArray()
}
# The text of the line, after `host=<host name> `, of a stop that was not made: the stderr line's own words, without its
# opening and its final period. And of a failed one: the person's message without its prefix, its period kept.
function Get-JuNotMadeText([string]$Msg) { 'stop not made reason=' + $Msg.Substring('agentspace: down -Unleased stopped nothing: '.Length).TrimEnd('.') }
function Get-JuFailedText([string]$Msg) { 'stop failed reason=' + $Msg.Substring('agentspace: '.Length) }
function Get-JuLogPath { Join-Path $script:Fx.H.StateDir 'release.log' }
# The problems with the line one run added to release.log, read as bytes: the file is $Before, unchanged, then exactly
# one line, a UTC time, `host=<host name>` and $Want. No problem quotes the line or $Want, which can hold a path.
function Get-JuLogProblems {
  param([Parameter(Mandatory)][string]$HostName, [Parameter(Mandatory)][string]$Want, [string]$Before = '')
  $q = [System.Collections.Generic.List[string]]::new()
  $logBytes = Get-FileBytesOrNull (Get-JuLogPath)
  if ($null -eq $logBytes) { $q.Add('release.log was not written'); return $q.ToArray() }
  if ($logBytes -contains 13) { $q.Add('release.log holds a carriage return') }
  if ($logBytes.Length -ge 3 -and $logBytes[0] -eq 0xEF -and $logBytes[1] -eq 0xBB -and $logBytes[2] -eq 0xBF) { $q.Add('release.log starts with a byte order mark') }
  $logText = [Text.UTF8Encoding]::new($false).GetString($logBytes)
  if (-not $logText.StartsWith($Before, [StringComparison]::Ordinal)) { $q.Add('The lines release.log held before the run were changed'); return $q.ToArray() }
  $added = $logText.Substring($Before.Length)
  if (-not $added.EndsWith("`n", [StringComparison]::Ordinal)) { $q.Add('What was added to release.log does not end in a line feed'); return $q.ToArray() }
  $addedLines = @($added.Substring(0, $added.Length - 1) -split "`n")
  if ($addedLines.Count -ne 1) { $q.Add("$($addedLines.Count) lines were added to release.log, not 1"); return $q.ToArray() }
  $timeForm = '\A[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z '
  $hostForm = 'host=' + [regex]::Escape($HostName) + ' '
  if ($addedLines[0] -cnotmatch $timeForm) { $q.Add('The line of release.log does not start with a UTC time and a space') }
  elseif ($addedLines[0] -cnotmatch ($timeForm + $hostForm)) { $q.Add("The line of release.log does not name the host as host=$HostName") }
  elseif ($addedLines[0] -cnotmatch ($timeForm + $hostForm + [regex]::Escape($Want) + '\z')) { $q.Add('The text of the line of release.log after the host is not the one the spec gives this end') }
  return $q.ToArray()
}
# The problems with a line that repeats the command's own message, which holds a path: the message is the one line of
# stderr, whose form the case checks.
function Get-JuLogSaysStderrProblems {
  param([Parameter(Mandatory)][string]$HostName, [Parameter(Mandatory)][AllowEmptyString()][string]$ErrText)
  $said = @($ErrText -split "`n" | Where-Object { $_ -ne '' })
  if ($said.Count -ne 1) { return 'Stderr is not the one line' }
  if (-not $said[0].StartsWith('agentspace: ', [StringComparison]::Ordinal)) { return 'The line of stderr has no agentspace prefix' }
  Get-JuLogProblems $HostName (Get-JuFailedText $said[0])
}
# The problem with a run that MUST write no line: release.log is there, as a file or as anything else.
function Get-JuNoLogProblems { if (Test-Path -LiteralPath (Get-JuLogPath)) { 'release.log was written' } }
# Puts text in release.log before the run, and makes it a folder, which no program can open as a file.
function Set-JuLog([string]$Content) {
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Get-JuLogPath)), [Text.UTF8Encoding]::new($false).GetBytes($Content))
}
function Get-JuLogFolderProblems {
  if (-not (Test-Path -LiteralPath (Get-JuLogPath) -PathType Container)) { return 'The folder at the path of release.log is gone' }
  if (@(Get-ChildItem -LiteralPath (Get-JuLogPath) -Force -Name).Count -ne 0) { 'Something was written in the folder at the path of release.log' }
}
# Answers the stop of the target host with an AWS failure.
function Set-JuStopFails([string]$ErrText, [int]$Code) {
  Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdA) @{ "ec2 stop-instances $script:IdA" = @(New-Step '' $ErrText $Code) })
}
# The lease records of the arms that hold nothing back, each a label and a record.
function Get-JuNotLive {
  @(
    @('a released lease of the project on the platform that would not have expired', (New-PfLease -Project 'agentspace' -State released -Expires (Get-PfAhead 30) -Released (Get-PfAgo 5)), 'no plant: the count of live leases is shared with status and the guard, so a one-edit plant of it fails their cases; the crate tests show it'),
    @('a ready lease of the project on the platform whose time has passed', (New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAgo 5)), 'no plant: the count of live leases is shared with status and the guard, so a one-edit plant of it fails their cases; the crate tests show it'),
    @('an unsatisfiable lease of the project on the platform', (New-PfLease -Project 'agentspace' -State unsatisfiable), 'no plant: the count of live leases is shared with status and the guard, so a one-edit plant of it fails their cases; the crate tests show it'),
    @('a live pending lease of another project on the platform', (New-PfLease -Project 'bravo' -State pending), 'no plant: the count of live leases is shared with status and the guard, so a one-edit plant of it fails their cases; the crate tests show it'),
    @('a live ready lease of the project on windows/amd64', (New-PfLease -Project 'agentspace' -Platform 'windows/amd64' -State ready -Expires (Get-PfAhead 30)), 'no plant: the count of live leases is shared with status and the guard, so a one-edit plant of it fails their cases; the crate tests show it'),
    @('a live pending lease of the project on linux/amd64', (New-PfLease -Project 'agentspace' -Platform 'linux/amd64' -State pending), 'no plant: the count of live leases is shared with status and the guard, so a one-edit plant of it fails their cases; the crate tests show it')
  )
}

Invoke-HostFile -FileName 'test-unmet-host-down-unleased.ps1' -Body {
  param($fx)
  $idA = $script:IdA
  $down = 'operator.md#down'
  $platforms = @('linux/arm64', 'linux/amd64', 'windows/amd64')
  function Get-JuArgs([string]$Platform, [string[]]$Extra = @()) {
    $a = @('down', '-Host', 'agentspace')
    if ($Platform -cne 'linux/arm64') { $a += @('-Platform', $Platform) }
    $a + $Extra
  }

  # ============ J8: a stop that is made ============
  $x = "${down}: J8 (D158 U4; a stop of a host no lease wants)"
  foreach ($plat in $platforms) {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    Test-HostCase "${x}: With no lease, down -Unleased stops the $platL host as down does, holds its provision.lock and not the lease state lock at the call, writes no alias, signs no certificate and changes no file but the host's folder (plants su1-dispatch-ignored, su4-leaselock-held, su5-runlock-dropped, su6-signs-after)" (Get-JuArgs $platL @('-Unleased')) @{
      Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
      Check = { param($run, $started) Get-JuLeftProblems $nm; Get-JuLockProblems $nm } } -Setup { Initialize-JuWorld -Platform $platL }
  }
  Test-HostCase "${x}: down -Unleased -Quiet prints nothing and stops the host all the same (no plant: -Quiet is shared with down, whose cases show it)" (Get-JuArgs 'linux/arm64' @('-Unleased', '-Quiet')) @{
    Exit = 0; Stderr = ''; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld }
  Test-HostCase "${x}: -unleased and -QUIET are read in any case, as every other parameter is (plant su1-dispatch-ignored)" @('down', '-host', 'agentspace', '-unleased', '-QUIET') @{
    Exit = 0; Stderr = ''; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld }
  foreach ($arm in (Get-JuNotLive)) {
    $label = $arm[0]; $record = $arm[1]; $tag = $arm[2]
    Test-HostCase "${x}: With $label, down -Unleased stops the linux/arm64 host ($tag)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
      Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
      Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld -Leases @($record) }
  }
  Test-HostCase "${x}: With a live ready lease of the project on linux/arm64, down -Unleased of its windows/amd64 host stops that host (plant su8-platform-arm64)" (Get-JuArgs 'windows/amd64' @('-Unleased')) @{
    Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuLeftProblems (Get-PfHostName 'agentspace' 'windows/amd64') } } -Setup {
    Initialize-JuWorld -Platform 'windows/amd64' -Leases @((New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAhead 30))) }

  # ============ J9: a live lease of the project on the platform stops nothing ============
  $x = "${down}: J9 (D158 U4; a lease wants the host)"
  foreach ($plat in $platforms) {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    foreach ($state in 'pending', 'ready') {
      $stL = $state
      $mk = {
        if ($stL -ceq 'ready') { New-PfLease -Project 'agentspace' -Platform $platL -State ready -Expires (Get-PfAhead 30) }
        else { New-PfLease -Project 'agentspace' -Platform $platL -State pending }
      }
      # su8 judges the lease on linux/arm64, which is this lease's own platform on the arm64 host, so only the other two carry it.
      $tags = if ($platL -ceq 'linux/arm64') { 'plants su1-dispatch-ignored, su3-live-never' } else { 'plants su1-dispatch-ignored, su3-live-never, su8-platform-arm64' }
      Test-HostCase "${x}: With a live $stL lease of the project on $platL, down -Unleased stops nothing: exit 0, the one line, no AWS call, nothing written ($tags)" (Get-JuArgs $platL @('-Unleased')) @{
        Exit = 0; Stderr = ((Get-JuMsgLive 'agentspace' $platL) + "`n"); Calls = @()
        Check = { param($run, $started) Get-JuLeftProblems $nm } } -Setup { Initialize-JuWorld -Platform $platL -Leases @((& $mk)) }
    }
  }
  foreach ($state in 'pending', 'ready') {
    $stL = $state
    $mk = {
      if ($stL -ceq 'ready') { New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAhead 30) }
      else { New-PfLease -Project 'agentspace' -State pending }
    }
    Test-HostCase "${x}: The line of a stop not made is printed under -Quiet too, with a live $stL lease, since -Quiet hides no reason (plant su7-line-quiet)" (Get-JuArgs 'linux/arm64' @('-Unleased', '-Quiet')) @{
      Exit = 0; Stderr = ((Get-JuMsgLive 'agentspace' 'linux/arm64') + "`n"); Calls = @()
      Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld -Leases @((& $mk)) }
  }
  Test-HostCase "${x}: A live lease among others holds the stop back: a released one, an expired one and one of another project beside a live pending one (plant su3-live-never)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 0; Stderr = ((Get-JuMsgLive 'agentspace' 'linux/arm64') + "`n"); Calls = @()
    Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup {
    Initialize-JuWorld -Leases @(
      (New-PfLease -Project 'agentspace' -State released -Expires (Get-PfAhead 30) -Released (Get-PfAgo 5)),
      (New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAgo 5)),
      (New-PfLease -Project 'bravo' -State ready -Expires (Get-PfAhead 30)),
      (New-PfLease -Project 'agentspace' -State pending)) }

  # ============ J10: a held provision.lock stops nothing ============
  $x = "${down}: J10 (D158 U4; a provisioning run or a deploy is making the host)"
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    Test-HostCase "${x}: A provision.lock held by another program stops nothing on the $platL host: exit 0, the one line, no AWS call (plant su2-held-stops)" (Get-JuArgs $platL @('-Unleased')) @{
      Exit = 0; Stderr = ((Get-JuMsgBusy $nm) + "`n"); Calls = @()
      Check = { param($run, $started) Get-JuLeftProblems $nm } } -Setup { Initialize-JuWorld -Platform $platL; Hold-ProvisionLock $nm }
  }
  Test-HostCase "${x}: The held lock is met before the leases are read: with a live lease too, it is the lock's line (plant su2-held-stops)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 0; Stderr = ((Get-JuMsgBusy 'agentspace') + "`n"); Calls = @()
    Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup {
    Initialize-JuWorld -Leases @((New-PfLease -Project 'agentspace' -State pending)); Hold-ProvisionLock 'agentspace' }
  Test-HostCase "${x}: The held lock is met before the lease state file is read: with the file missing, it is the lock's line and exit 0, never the guard's message (plants su2-held-stops, ul7-folder-made)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 0; Stderr = ((Get-JuMsgBusy 'agentspace') + "`n"); Calls = @()
    Check = { param($run, $started)
      if (Test-Path -LiteralPath $fx.H.StateDir) { 'A state folder was made' }
      Get-NothingSignedProblems -ProvisionLockOf 'agentspace' } } -Setup { Initialize-JuWorld -NoLeaseFile; Hold-ProvisionLock 'agentspace' }
  Test-HostCase "${x}: The line of a stop not made is printed under -Quiet too, for a held lock (no plant: su7 hides the live lease's line, and the held lock's is a second line no one-edit plant differs on)" (Get-JuArgs 'linux/arm64' @('-Unleased', '-Quiet')) @{
    Exit = 0; Stderr = ((Get-JuMsgBusy 'agentspace') + "`n"); Calls = @()
    Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld; Hold-ProvisionLock 'agentspace' }

  # ============ J11: a lease state file that cannot be read ============
  $x = "${down}: J11 (D158 U4; a guess is never acted on)"
  Test-HostCase "${x}: A lease state file that is missing is not no leases: down -Unleased fails with the guard's message, exit 1, no AWS call, and makes no state folder and no lease state lock (plants su9-exists-other, ul7-folder-made)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 1; StderrLines = @("re:$script:JuMsgMissing"); Calls = @()
    Check = { param($run, $started)
      if (@($run.Stderr -split "`n" | Where-Object { $_ -ne '' }).Count -ne 1) { 'Stderr is not the one line' }
      if (Test-Path -LiteralPath $fx.H.StateDir) { 'A state folder, and so perhaps a lease state lock, was made' }
      Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld -NoLeaseFile }
  foreach ($l in @(
      @('not JSON', '{"version":0,"leases":['),
      @('of version 1', ('{"version":1,"leases":[]}' + "`n")),
      @('empty', '')
    )) {
    $text = $l[1]
    Test-HostCase "${x}: A lease state file that is $($l[0]) is not no leases: down -Unleased fails with the guard's message, exit 1, no AWS call (plant su10-unreadable-none)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
      Exit = 1; StderrLines = @("re:$script:JuMsgBad"); Calls = @()
      Check = { param($run, $started)
        if (@($run.Stderr -split "`n" | Where-Object { $_ -ne '' }).Count -ne 1) { 'Stderr is not the one line' }
        Get-JuLeftProblems 'agentspace' } } -Setup { Initialize-JuWorld -LeasesText $text }
  }

  # ============ J12: a refused stop, and plain down ============
  $x = "${down}: J12 (D158 U4; the stop alone)"
  Test-HostCase "${x}: A stop that AWS refuses fails the command, exit 1, with the AWS CLI's text and signs nothing (no plant: down signs only after a stop that was made, so su6 signs nothing here; J8 fails on it)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 1; Stderr = "agentspace: $script:JuStopRefused`n"; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuLeftProblems 'agentspace' } } -Setup {
    Initialize-JuWorld
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdA) @{ "ec2 stop-instances $script:IdA" = @(New-Step '' $script:JuStopRefused 254) })
  }
  Test-HostCase "${x}: Plain down beside a live ready lease still stops the host and signs for it, as it did before -Unleased (no plant: a control that the new line changes nothing of down)" @('down', '-Host', 'agentspace') @{
    Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-SignProblems 'agentspace' } } -Setup {
    Initialize-JuWorld -Leases @((New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAhead 30))) }

  # ============ J13: the command line ============
  $x = "${down}: J13 (D158 U4; operator.md, Command line)"
  foreach ($l in @(
      @('-All, given after it', @('down', '-Unleased', '-All'), $script:JuMsgAndAll, 'plant su11-all-accepted'),
      @('-All, given before it', @('down', '-All', '-Unleased'), $script:JuMsgAndAll, 'plant su11-all-accepted'),
      @('no -Host', @('down', '-Unleased'), $script:JuMsgNeedsHost, 'plant su13-no-host-ok'),
      @('status', @('status', '-Host', 'agentspace', '-Unleased'), $script:JuMsgApplies, 'plant su12-any-command'),
      @('sync', @('sync', '-Host', 'agentspace', '-Unleased'), $script:JuMsgApplies, 'plant su12-any-command'),
      @('grow', @('grow', '-Host', 'agentspace', '-Unleased'), $script:JuMsgApplies, 'plant su12-any-command'),
      @('retire', @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace', '-Unleased'), $script:JuMsgApplies, 'plant su12-any-command'),
      @('status -All', @('status', '-All', '-Unleased'), $script:JuMsgApplies, 'plant su12-any-command')
    )) {
    $line = [string[]]$l[1]; $msg = $l[2]
    Test-HostCase "${x}: -Unleased is refused with $($l[0]): exit 1, its own line, no AWS call, nothing written ($($l[3]))" $line @{
      Exit = 1; Stderr = "$msg`n"; Calls = @()
      Check = { param($run, $started)
        if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $script:JuHostsBefore)) { 'hosts.json was changed' }
        Get-NothingSignedProblems } } -Setup { Initialize-JuWorld }
  }

  # ============ J14: a stop EC2 accepted is logged ============
  $k14 = 'D175 K14; state.md, The release log'
  $x = "${down}: J14 ($k14)"
  foreach ($plat in $platforms) {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $tags = if ($platL -ceq 'linux/arm64') { 'plants su1-dispatch-ignored, ul1-accepted-unlogged' } else { 'plants su1-dispatch-ignored, ul1-accepted-unlogged, ul11-project-name' }
    Test-HostCase "${x}: A stop EC2 accepted on the $platL host adds the one line host=$nm stop accepted to release.log ($tags)" (Get-JuArgs $platL @('-Unleased')) @{
      Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
      Check = { param($run, $started) Get-JuLogProblems $nm 'stop accepted' } } -Setup { Initialize-JuWorld -Platform $platL }
  }
  $asked = "2026-01-01T00:00:00Z lease=00000000-0000-4000-8000-000000000000 stop asked project=agentspace platform=linux/arm64`n"
  Test-HostCase "${x}: With -Quiet, as a release runs it, the line is added after the stop asked line that is there, which stays as it was (plants su1-dispatch-ignored, ul1-accepted-unlogged)" (Get-JuArgs 'linux/arm64' @('-Unleased', '-Quiet')) @{
    Exit = 0; Stderr = ''; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuLogProblems 'agentspace' 'stop accepted' -Before $asked } } -Setup { Initialize-JuWorld; Set-JuLog $asked }

  # ============ J15: a live lease is logged ============
  $x = "${down}: J15 ($k14)"
  foreach ($arm in @(
      @('linux/arm64', 'ready', 'plants su1-dispatch-ignored, su3-live-never, ul2-live-accepted'),
      @('linux/arm64', 'pending', 'plants su1-dispatch-ignored, su3-live-never, ul2-live-accepted'),
      @('windows/amd64', 'pending', 'plants su1-dispatch-ignored, su3-live-never, su8-platform-arm64, ul2-live-accepted, ul11-project-name')
    )) {
    $platL = $arm[0]; $stL = $arm[1]; $tags = $arm[2]
    $nm = Get-PfHostName 'agentspace' $platL
    $live = Get-JuMsgLive 'agentspace' $platL
    $mk = {
      if ($stL -ceq 'ready') { New-PfLease -Project 'agentspace' -Platform $platL -State ready -Expires (Get-PfAhead 30) }
      else { New-PfLease -Project 'agentspace' -Platform $platL -State pending }
    }
    Test-HostCase "${x}: A live $stL lease of the project on $platL adds the one line stop not made, with the words of the stderr line ($tags)" (Get-JuArgs $platL @('-Unleased')) @{
      Exit = 0; Stderr = "$live`n"; Calls = @()
      Check = { param($run, $started) Get-JuLogProblems $nm (Get-JuNotMadeText $live) } } -Setup { Initialize-JuWorld -Platform $platL -Leases @((& $mk)) }
  }

  # ============ J16: a held provision.lock is logged ============
  $x = "${down}: J16 ($k14)"
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $busy = Get-JuMsgBusy $nm
    $tags = if ($platL -ceq 'linux/arm64') { 'plants su1-dispatch-ignored, su2-held-stops, ul3-held-accepted' } else { 'plants su1-dispatch-ignored, su2-held-stops, ul3-held-accepted, ul11-project-name' }
    Test-HostCase "${x}: A provision.lock held by another program on the $platL host adds the one line stop not made, with the words of the stderr line ($tags)" (Get-JuArgs $platL @('-Unleased')) @{
      Exit = 0; Stderr = "$busy`n"; Calls = @()
      Check = { param($run, $started) Get-JuLogProblems $nm (Get-JuNotMadeText $busy) } } -Setup { Initialize-JuWorld -Platform $platL; Hold-ProvisionLock $nm }
  }

  # ============ J17: a stop AWS refuses is logged ============
  $x = "${down}: J17 ($k14)"
  $twoLines = "$script:JuStopRefused`nA second line of it."
  foreach ($arm in @(
      @('An expired sign-in', $script:JuNoSignIn, 255, $script:JuMsgSignIn, 'the sign-in message less its prefix', 'plants su1-dispatch-ignored, ul4-aws-unlogged, ul8-prefix-kept'),
      @('A stop that AWS refuses', $script:JuStopRefused, 254, "agentspace: $script:JuStopRefused", 'the text of the AWS CLI', 'plants su1-dispatch-ignored, ul4-aws-unlogged, ul8-prefix-kept'),
      @('A refusal of two lines', $twoLines, 254, "agentspace: $twoLines", 'its line break written as ?', 'plants su1-dispatch-ignored, ul4-aws-unlogged, ul8-prefix-kept, ul12-breaks-kept')
    )) {
    $awsText = $arm[1]; $awsCode = $arm[2]; $spoken = $arm[3]
    Test-HostCase "${x}: $($arm[0]) fails the command as it did, exit 1, and adds the one line stop failed with $($arm[4]) ($($arm[5]))" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
      Exit = 1; Stderr = "$spoken`n"; Calls = @(Get-CallStop $idA)
      Check = { param($run, $started) Get-JuLogProblems 'agentspace' ((Get-JuFailedText $spoken).Replace("`n", '?')) } } -Setup { Initialize-JuWorld; Set-JuStopFails $awsText $awsCode }
  }

  # ============ J18: a lease state file that cannot be read is logged ============
  $x = "${down}: J18 ($k14)"
  Test-HostCase "${x}: A lease state file that is not JSON fails the command as it did, exit 1, and adds the one line stop failed with the command's own message (plants su1-dispatch-ignored, su10-unreadable-none, ul5-leases-unlogged, ul8-prefix-kept)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 1; StderrLines = @("re:$script:JuMsgBad"); Calls = @()
    Check = { param($run, $started) Get-JuLogSaysStderrProblems 'agentspace' $run.Stderr } } -Setup { Initialize-JuWorld -LeasesText '{"version":0,"leases":[' }
  Test-HostCase "${x}: A lease state file that is missing from a state folder that is there fails the command as it did, exit 1, and adds the one line stop failed with the command's own message (plants su1-dispatch-ignored, ul5-leases-unlogged, ul8-prefix-kept)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 1; StderrLines = @("re:$script:JuMsgMissing"); Calls = @()
    Check = { param($run, $started) Get-JuLogSaysStderrProblems 'agentspace' $run.Stderr } } -Setup { Initialize-JuWorld -NoLeaseFile; New-HomeFolder $fx.H.StateDir }

  # ============ J19: a failure before the host's record is found is logged ============
  $x = "${down}: J19 ($k14)"
  $noHost = Get-JuMsgNoHost 'charlie'
  Test-HostCase "${x}: A host with no record fails the command as down fails, exit 1, and adds the one line stop failed with the command's own message (plants su1-dispatch-ignored, su14-no-record-ok, ul8-prefix-kept, ul10-no-record-unlogged)" @('down', '-Host', 'charlie', '-Unleased') @{
    Exit = 1; Stderr = "$noHost`n"; Calls = @()
    Check = { param($run, $started) Get-JuLogProblems 'charlie' (Get-JuFailedText $noHost) } } -Setup { Initialize-JuWorld }
  Test-HostCase "${x}: A host registry that is not valid fails the command as down fails, exit 1, and adds the one line stop failed with the command's own message (plants su1-dispatch-ignored, ul8-prefix-kept, ul10-no-record-unlogged)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 1; StderrLines = @("re:$script:JuMsgBadHosts"); Calls = @()
    Check = { param($run, $started) Get-JuLogSaysStderrProblems 'agentspace' $run.Stderr } } -Setup { Initialize-JuWorld; Set-HostsFile ([Text.Encoding]::ASCII.GetBytes('not json')) }

  # ============ J20: a release.log that cannot be written changes nothing ============
  $x = "${down}: J20 ($k14)"
  Test-HostCase "${x}: With release.log a folder, the stop is still made, exit 0, with the same line on stderr, and nothing is written in the folder (plant ul6-log-fails)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuLogFolderProblems } } -Setup { Initialize-JuWorld; New-HomeFolder (Get-JuLogPath) }
  $liveArm = Get-JuMsgLive 'agentspace' 'linux/arm64'
  Test-HostCase "${x}: With release.log a folder and a live pending lease, nothing is stopped, exit 0, with the same line on stderr, and nothing is written in the folder (plants su1-dispatch-ignored, su3-live-never, ul6-log-fails)" (Get-JuArgs 'linux/arm64' @('-Unleased')) @{
    Exit = 0; Stderr = "$liveArm`n"; Calls = @()
    Check = { param($run, $started) Get-JuLogFolderProblems } } -Setup {
    Initialize-JuWorld -Leases @((New-PfLease -Project 'agentspace' -State pending)); New-HomeFolder (Get-JuLogPath) }

  # ============ J21: a missing state folder is not made ============
  $x = "${down}: J21 ($k14)"
  Test-HostCase "${x}: A host with no record and no state folder fails the command as down fails, exit 1, and no state folder is made for the line, as J10 and J11 show for a held lock and a missing lease state file (plants su14-no-record-ok, ul7-folder-made)" @('down', '-Host', 'charlie', '-Unleased') @{
    Exit = 1; Stderr = "$noHost`n"; Calls = @()
    Check = { param($run, $started) if (Test-Path -LiteralPath $fx.H.StateDir) { 'A state folder was made' } } } -Setup { Initialize-JuWorld -NoLeaseFile }

  # ============ J22: the runs that write no line ============
  $x = "${down}: J22 ($k14)"
  Test-HostCase "${x}: Plain down stops the host, exit 0, and writes no line (plant ul9-plain-down-line)" @('down', '-Host', 'agentspace') @{
    Exit = 0; Stderr = "Stopping $idA.`n"; Calls = @(Get-CallStop $idA)
    Check = { param($run, $started) Get-JuNoLogProblems } } -Setup { Initialize-JuWorld }
  Test-HostCase "${x}: down -All stops every host, exit 0, and writes no line (no plant: ul9 plants plain down of one host, and -All runs the stop alone)" @('down', '-All') @{
    Exit = 0; StderrLines = @("Stopping $script:IdBox.", "Stopping $idA.", "Stopping $script:IdC."); Calls = @((Get-CallStop $script:IdBox), (Get-CallStop $idA), (Get-CallStop $script:IdC))
    Check = { param($run, $started) Get-JuNoLogProblems } } -Setup { Initialize-JuWorld }
  foreach ($arm in @(
      @('without -Host', @('down', '-Unleased'), $script:JuMsgNeedsHost, 'plant su13-no-host-ok'),
      @('with -All', @('down', '-All', '-Unleased'), $script:JuMsgAndAll, 'plant su11-all-accepted'),
      @('with status', @('status', '-Host', 'agentspace', '-Unleased'), $script:JuMsgApplies, 'plant su12-any-command')
    )) {
    $usageArgs = [string[]]$arm[1]; $spoken = $arm[2]
    Test-HostCase "${x}: The usage error of -Unleased $($arm[0]), exit 1, writes no line ($($arm[3]))" $usageArgs @{
      Exit = 1; Stderr = "$spoken`n"; Calls = @()
      Check = { param($run, $started) Get-JuNoLogProblems } } -Setup { Initialize-JuWorld }
  }
}
Exit-ConformanceRun
