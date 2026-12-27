#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md and docs/state.md document, with a
# stand-in for the AWS CLI (a program outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE SIGN-IN'S END (E1.16-T01-S05, card #0605; D215 E1 to E3; D216 P7; docs/keeper.md, "The sign-in's end"). A keeper (-Watch) reads when the
# newest AWS sign-in ends at most once in 24 hours: `aws configure get source_profile --profile agentspace-stacks`, then the same for
# agentspace-run-command when the first names none, then `aws configure get region` of that source profile, then
# `aws signin list-sessions --region <region> --output json`, one limit of 60 seconds over them all. From 8 days before that end it writes
# `sign-in ends at=<date> <time> do=aws login --remote` to <state>\idle.log, `sign-in ended at=...` from the end on, and a read that fails is
# `idle failed step=sign-in reason=<reason>`. The read's time goes to <state>\sign-in-read.json. It checks behavior that a keeper before #0605
# does not have, so it is expected to FAIL against such a keeper.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the keeper's own arguments
# unchanged: <program> -SshExe <stub> -Watch -IntervalSeconds 1 -MaxPasses <n> -IdleIntervalSeconds 2. Each runs with a throwaway USERPROFILE
# and state folder. AGENTSPACE_AWS_CMD names the stand-in aws-sign-in-stub.cmd, copied into the case's home, which records each call's raw
# arguments and answers from files beside it, and the record keeper-common.ps1's New-CaseHome writes is removed first. No case has a host
# registry or a lease, so no holder is started and the keeper's passes do nothing, but for S10, which counts passes and proof checks. The other
# seams name keeper-common.ps1's tripwires and programs that do not exist. No real AWS settings file is read, and no AWS call is made.
#
# Cases (one result line per check, each named `keeper.md#the-sign-ins-end (S<n>): <text> (plant <tag>)`, or `(no plant: <why>)`):
#   S1   A sign-in that ends in 9 days: the three calls, the record, and no line.
#   S2   One that ends in 6 days and 5 hours: the exact line, its date and time in the laptop's zone as TimeZoneInfo.Local gives that instant.
#   S3   One that ended a day ago: `sign-in ended at=...`.
#   S4   Several entries: the newest by issuedAt is read, though an older one ends later.
#   S5   The region asked is the source profile's, agentspace-stacks' first and else agentspace-run-command's, never the default's nor the
#        region of agentspace's own regions file.
#   S6   No region: `The AWS settings name no region.`, and no list-sessions.
#   S7   list-sessions prints nothing: `aws signin list-sessions listed no active sign-in.`, and nothing is said to have ended.
#   S8   list-sessions fails with an expired sign-in: the reason that says so and names aws login --remote.
#   S9   A keeper started again within the day makes no call.
#   S10  list-sessions hangs: it is ended after 60 seconds with its tree and one line, while the passes and the proof check go on.
#   S11  The exact argument vectors of the calls, with no --profile at list-sessions.
#   S12  An answer and an error full of made-up IDs: no line of idle.log holds any of them.
#   S13  A newer entry of another status (REVOKED, made up) that ends later, beside an older ACTIVE one that ends in 3 days: that one's exact line.
#   S14  Entries of which none is ACTIVE: `aws signin list-sessions listed no active sign-in.`, and nothing is said to have ended.
#
# Timing: every wait is on what a case checks for, with a deadline, never a fixed sleep. A read's line is written before its record, so a case
# waits for the record and then reads the log.
#
# THE PLANT TABLE is conformance\keeper\sign-in-plants.md, its patches in conformance\keeper\plants\patches\ (si1 to si3).
#
# What it touches: the same as test-keeper.ps1 (conformance/keeper/keeper-common.ps1): a throwaway folder per case under $env:TEMP, the
# harness's child environment for it on every process, and only processes this run started, each stopped by a checked PID. The real
# %USERPROFILE%\.agentspace, ~/.ssh, ssh.exe, the keeper task, the real AWS CLI and its settings are never read, written, listed or hashed, and
# no AWS call is made. Every write and delete goes through Assert-ConformancePath at the call. A check reports a mismatch by name or count,
# never by the value of a variable it captured.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary line; exit 0 when every check
# passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-unmet-keeper-sign-in.ps1 [-Case <wildcard>]
param([string]$Case = '*')
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED keeper.md#the-sign-ins-end: The keeper specified is a Windows keeper; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

. (Join-Path $PSScriptRoot 'keeper-common.ps1')

# Resolved before the first case, which strips AGENTSPACE_* from the environment.
$keeperCmd = Resolve-KeeperProgram
if (-not $keeperCmd -or -not (Test-Path -LiteralPath $keeperCmd -PathType Leaf)) {
  Write-ConformanceResult -Name 'keeper.md#command-line: The program that AGENTSPACE_KEEPER_CMD names exists' -Status FAIL -Reason $(if ($keeperCmd) { 'The variable names a path that is not a file.' } else { 'Neither the variable nor its default names a program.' })
  Exit-ConformanceRun
}

# The run's folder is made inside this try, with everything after it down to the closing finally, so that the
# finally removes it whatever throws (D144 C10, #0391). The lines between are not indented, to keep the diff small.
try {
Initialize-KeeperRun

$script:caseId = ''
$script:spec = 'keeper.md#the-sign-ins-end'
$script:caseHome = $null
$script:stand = $null
$timeRx = '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ'

function Test-Selected([string]$Id) { $Id -like $Case }

function Format-Masked([string]$Message) {
  $t = $Message.Replace($script:temp, '<run>')
  ConvertTo-ConformanceMasked $t
}

function Add-SignInCheck([bool]$Ok, [string]$CheckText, [string[]]$Plants = @(), [string]$NoPlant = '', [string]$Why = '') {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  $name = "$($script:spec) ($($script:caseId)): $CheckText $tag"
  if ($Ok) { Write-ConformanceResult -Name $name -Status PASS; return }
  if (-not $Why) { $Why = 'The check did not hold.' }
  Write-ConformanceResult -Name $name -Status FAIL -Reason (Format-Masked $Why)
}

# ---- Times ----

# The current second, whole.
function Get-WholeNow { $n = [DateTime]::UtcNow; [DateTime]::new($n.Ticks - ($n.Ticks % 10000000), [DateTimeKind]::Utc) }
function Get-EpochSeconds([DateTime]$T) { [DateTimeOffset]::new($T.ToUniversalTime()).ToUnixTimeSeconds() }

# The end as keeper.md writes it: in the laptop's zone, at that instant's offset, cut down to its whole minute, `<YYYY-MM-DD> <h:mm><am|pm>`.
function Format-End([DateTime]$End) {
  $utc = $End.ToUniversalTime()
  $minute = [DateTime]::new($utc.Ticks - ($utc.Ticks % 600000000), [DateTimeKind]::Utc)
  $local = [TimeZoneInfo]::ConvertTimeFromUtc($minute, [TimeZoneInfo]::Local)
  $local.ToString('yyyy-MM-dd h:mm', $ci) + $(if ($local.Hour -lt 12) { 'am' } else { 'pm' })
}

# ---- The stand-in ----

function Set-StandFile([string]$Name, [string]$Content) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir $Name)), $Content, [Text.UTF8Encoding]::new($false))
}

# One entry of the answer, its times in whole Unix seconds. Only an entry whose status is ACTIVE counts (keeper.md, The answer).
function Get-Entry([DateTime]$Issued, [DateTime]$Expires, [string]$More = '', [string]$Status = 'ACTIVE') {
  '{"status":"' + $Status + '","issuedAt":' + (Get-EpochSeconds $Issued) + ',"expiresAt":' + (Get-EpochSeconds $Expires) + $More + '}'
}
function Set-Sessions([string[]]$Entries) { Set-StandFile 'list.json' ('{"items":[' + ($Entries -join ',') + ']}' + "`r`n") }
# One sign-in, issued 80 days ago, that ends at -End.
function Set-OneSession([DateTime]$End) { Set-Sessions @(Get-Entry ([DateTime]::UtcNow.AddDays(-80)) $End) }

# Copies the stand-in into the case's home, names it through AGENTSPACE_AWS_CMD, removes the record keeper-common.ps1 wrote, and writes the
# answers the cases share: agentspace-stacks signs in through the profile signed-in, whose region is us-west-2, and one sign-in that ends in 6
# days.
function New-SignInStandIn {
  $dir = Join-Path $script:caseHome.UserProfile 'sign-in-standin'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  $program = Join-Path $dir 'aws-sign-in-stub.cmd'
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'aws-sign-in-stub.cmd') -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path $program)
  if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { throw 'The stand-in was not copied into the home.' }
  $script:stand = [pscustomobject]@{ Dir = $dir; Aws = $program }
  Set-CaseEnvironment @{ AGENTSPACE_AWS_CMD = $program }
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.StateDir 'sign-in-read.json'))
  Set-StandFile 'source-agentspace-stacks.txt' "signed-in`r`n"
  Set-StandFile 'region-signed-in.txt' "us-west-2`r`n"
  Set-StandFile 'region-default.txt' "eu-central-1`r`n"
  Set-OneSession (Get-WholeNow).AddDays(6)
}

# The calls the stand-in recorded, each as its arguments joined by one space. The raw text is what cmd.exe handed the batch: each argument in
# double quotes, none holding a space or a quote.
function Read-AwsCalls {
  $p = Join-Path $script:stand.Dir 'aws-calls.txt'
  if (-not (Test-Path -LiteralPath $p)) { return }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $content = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  foreach ($l in ($content -split "`r?`n" | Where-Object { $_ -ne '' })) {
    if ($l -cmatch '\A\s*\d{1,2}:\d\d:\d\d[.,]\d\d\s+(.*)\z') { ($Matches[1].Trim() -split ' +' | ForEach-Object { $_.Trim('"') }) -join ' ' } else { '?' }
  }
}

$sourceStacks = 'configure get source_profile --profile agentspace-stacks'
$sourceRunCommand = 'configure get source_profile --profile agentspace-run-command'
$regionSignedIn = 'configure get region --profile signed-in'
$listWest = 'signin list-sessions --region us-west-2 --output json'
$usualCalls = @($sourceStacks, $regionSignedIn, $listWest) -join '|'
function Get-CallJoin { @(Read-AwsCalls) -join '|' }

# ---- Reading what a case left ----

# <state>\idle.log's lines, each without its time; a line not of the form `<time> <text>` stays whole.
function Read-SignInLog {
  $p = Join-Path $script:caseHome.StateDir 'idle.log'
  if (-not (Test-Path -LiteralPath $p)) { return }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $content = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  foreach ($l in ($content -split "`r?`n" | Where-Object { $_ -ne '' })) { if ($l -cmatch ('\A' + $timeRx + ' (.*)\z')) { $Matches[1] } else { $l } }
}
function Test-ReadRecord { Test-Path -LiteralPath (Join-Path $script:caseHome.StateDir 'sign-in-read.json') }
function Get-LogReason {
  $l = @(Read-SignInLog)
  if ($l.Count -eq 0) { return 'idle.log holds no line.' }
  'idle.log ends: ' + (($l | Select-Object -Last 4) -join ' | ')
}

# ---- The keeper ----

function Start-SignInKeeper([int]$Passes = 600, [string]$Tag = 'watch') {
  Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', "$Passes", '-IdleIntervalSeconds', '2') $stub -Tag $Tag
}

# Runs a keeper until it has made its read (its record is there), takes what it left, stops it and waits for it to be gone. Stop-Watch does not
# wait, and a keeper started while the first still holds the keeper lock makes no pass and no call, so a case would pass for the wrong reason.
function Invoke-OneRead {
  $p = Start-SignInKeeper
  $made = Wait-Until { Test-ReadRecord } 90 $p
  $result = [pscustomobject]@{ Made = $made; Lines = @(Read-SignInLog); Calls = (Get-CallJoin) }
  Stop-Watch $p
  if (-not $p.WaitForExit(30000)) { throw 'The keeper that made the first read was still running 30 seconds after it was stopped.' }
  $result
}

# The one result shared by most cases: the read was made, with these calls and these lines alone.
function Add-ReadCheck($Read, [string[]]$Lines, [string]$Calls, [string]$Text, [string[]]$Plants = @(), [string]$NoPlant = '') {
  $got = @($Read.Lines) -join '|'
  $ok = $Read.Made -and $got -ceq ($Lines -join '|') -and $Read.Calls -ceq $Calls
  Add-SignInCheck $ok $Text -Plants $Plants -NoPlant $NoPlant -Why "Read made: $($Read.Made). Lines: $got. Calls: $($Read.Calls)."
}

function Add-SignInTripwires {
  $a = Get-KeeperTripwireStarts 'aws'; $s = Get-KeeperTripwireStarts 'ssh'; $scp = Get-KeeperTripwireStarts 'scp'
  Add-SignInCheck ($a -eq 0 -and $s -eq 0 -and $scp -eq 0) 'No aws, ssh or scp tripwire was started' -NoPlant 'the seam names the stand-in, and no plant changes that' -Why "Starts: aws $a, ssh $s, scp $scp."
}

function Invoke-SignInCase([string]$Id, [scriptblock]$Body) {
  $script:caseId = $Id
  $script:caseHome = New-CaseHome
  try {
    New-SignInStandIn
    Write-Leases @()
    & $Body
    Add-SignInTripwires
  } catch {
    Add-SignInCheck $false 'No unexpected error' -NoPlant 'an error of the check is no outcome of a plant' -Why "An error stopped the case: $($_.Exception.Message)"
  } finally { Stop-RunProcesses }
}

# ---- The cases ----

if (Test-Selected 'S1') { Invoke-SignInCase 'S1' {
  Set-OneSession (Get-WholeNow).AddDays(9)
  Add-ReadCheck (Invoke-OneRead) @() $usualCalls 'A sign-in that ends in 9 days: the three calls, the record and no line' -NoPlant 'no plant of the table changes the limit of 8 days, which the crate''s tests show'
} }

if (Test-Selected 'S2') { Invoke-SignInCase 'S2' {
  $end = (Get-WholeNow).AddDays(6).AddHours(5)
  Set-OneSession $end
  Add-ReadCheck (Invoke-OneRead) @("sign-in ends at=$(Format-End $end) do=aws login --remote") $usualCalls 'The line gives the end''s date and time in the laptop''s zone at that instant' -Plants 'si1-zone-unread'
} }

if (Test-Selected 'S3') { Invoke-SignInCase 'S3' {
  $end = (Get-WholeNow).AddDays(-1)
  Set-OneSession $end
  Add-ReadCheck (Invoke-OneRead) @("sign-in ended at=$(Format-End $end) do=aws login --remote") $usualCalls 'A sign-in past its end is said to have ended' -Plants 'si1-zone-unread'
} }

if (Test-Selected 'S4') { Invoke-SignInCase 'S4' {
  $base = Get-WholeNow
  $end = $base.AddDays(3)
  Set-Sessions @((Get-Entry $base.AddDays(-60) $base.AddDays(30)), (Get-Entry $base.AddDays(-1) $end), (Get-Entry $base.AddDays(-20) $base.AddDays(70)))
  Add-ReadCheck (Invoke-OneRead) @("sign-in ends at=$(Format-End $end) do=aws login --remote") $usualCalls 'Of several entries the newest by issuedAt is read, though others end later' -Plants 'si1-zone-unread'
} }

if (Test-Selected 'S5') { Invoke-SignInCase 'S5' {
  $agentspace = Join-Path $script:caseHome.UserProfile '.agentspace'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $agentspace) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $agentspace 'regions.json')), '{"version":0,"current":"us-east-1"}' + "`n")
  Set-OneSession (Get-WholeNow).AddDays(9)
  Add-ReadCheck (Invoke-OneRead) @() $usualCalls 'The region is that of agentspace-stacks'' source profile, not the default''s nor agentspace''s own regions file''s' -NoPlant 'the crate''s tests show it'
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.StateDir 'sign-in-read.json'))
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir 'source-agentspace-stacks.txt'))
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir 'aws-calls.txt'))
  Set-StandFile 'source-agentspace-run-command.txt' "other`r`n"
  Set-StandFile 'region-other.txt' "us-east-2`r`n"
  Add-ReadCheck (Invoke-OneRead) @() (@($sourceStacks, $sourceRunCommand, 'configure get region --profile other', 'signin list-sessions --region us-east-2 --output json') -join '|') 'With no agentspace-stacks profile, agentspace-run-command''s source profile gives the region' -NoPlant 'the crate''s tests show it'
} }

if (Test-Selected 'S6') { Invoke-SignInCase 'S6' {
  foreach ($f in 'source-agentspace-stacks.txt', 'region-default.txt') { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir $f)) }
  Add-ReadCheck (Invoke-OneRead) @('idle failed step=sign-in reason=The AWS settings name no region.') (@($sourceStacks, $sourceRunCommand, 'configure get region') -join '|') 'With no region the read fails, and list-sessions is not run' -NoPlant 'the crate''s tests show it'
} }

if (Test-Selected 'S7') { Invoke-SignInCase 'S7' {
  Set-StandFile 'list.json' ''
  Add-ReadCheck (Invoke-OneRead) @('idle failed step=sign-in reason=aws signin list-sessions listed no active sign-in.') $usualCalls 'A region with no sign-in is a failed read, never one that has ended' -NoPlant 'the crate''s tests show it'
} }

if (Test-Selected 'S8') { Invoke-SignInCase 'S8' {
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir 'list.json'))
  Set-StandFile 'list.err' "Your session has expired. Please reauthenticate using 'aws login'.`r`n"
  Set-StandFile 'list.exit' "255`r`n"
  Add-ReadCheck (Invoke-OneRead) @('idle failed step=sign-in reason=aws signin list-sessions exited 255: the AWS sign-in has expired. Run aws login --remote.') $usualCalls 'An expired sign-in is said, with aws login --remote' -NoPlant 'the crate''s tests show it'
} }

if (Test-Selected 'S9') { Invoke-SignInCase 'S9' {
  $first = Invoke-OneRead
  $lines = @($first.Lines)
  # A keeper writes its guard's line at its first iteration, which it reaches only with the keeper lock. A pass with no host and no lease
  # writes nothing, so that line is what board-holder.log shows of the second keeper.
  $guardBefore = @((Read-LogLines -IncludeGuard) | Where-Object { Test-GuardLine $_ }).Count
  $p = Start-SignInKeeper 5 -Tag 'again'
  $code = Wait-Watch $p 120
  $again = Get-CallJoin
  $log = @((Read-LogLines -IncludeGuard))
  $guardMore = @($log | Where-Object { Test-GuardLine $_ }).Count - $guardBefore
  $other = @($log | Where-Object { $_ -cmatch ' another keeper is running ' }).Count
  Add-SignInCheck ($code -eq 0 -and $other -eq 0 -and $guardMore -eq 1) 'The keeper started again holds the keeper lock and runs its loop' -NoPlant 'it is the ground of the next check' -Why "Exit: $code. Another-keeper lines: $other. Guard lines it added: $guardMore."
  Add-SignInCheck ($first.Made -and $lines.Count -eq 1 -and $code -eq 0 -and $other -eq 0 -and $guardMore -eq 1 -and $again -ceq $usualCalls -and (@(Read-SignInLog) -join '|') -ceq ($lines -join '|')) 'A keeper started again within the day makes no call and writes no line' -Plants 'si2-restart-reads-again' -Why "Exit: $code. Calls: $again. $(Get-LogReason)"
} }

if (Test-Selected 'S10') { Invoke-SignInCase 'S10' {
  $agentspace = Join-Path $script:caseHome.UserProfile '.agentspace'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $agentspace) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $agentspace 'hosts.json')), $script:boxRegistryJson + "`n")
  Write-Leases @(New-ReadyRecord 'a' '2099-01-01T00:00:00Z')
  Set-StandFile 'list.hang' "hang`r`n"
  # -SshExe names no file, so each pass with the ready lease logs one `failed` line and starts nothing.
  $missing = Join-Path $script:caseHome.UserProfile 'no-ssh.cmd'
  $p = Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', '600', '-IdleIntervalSeconds', '2', '-BackoffBaseSeconds', '1', '-BackoffMaxSeconds', '1') $missing
  $held = Join-Path $script:stand.Dir 'held.txt'
  # Whether the stand-in that hangs, or a program it started, still runs: each holds held.txt open.
  $isHeld = {
    if (-not (Test-Path -LiteralPath $held)) { return $false }
    try { $fs = [IO.File]::Open($held, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None); $fs.Dispose(); $false } catch [IO.FileNotFoundException] { $false } catch { $true }
  }
  $passes = { @((Read-LogLines) | Where-Object { $_ -cmatch '\A\S+ failed lease=[0-9a-f]{8}-' }).Count }
  $checks = { @((Read-SignInLog) | Where-Object { $_ -clike 'idle failed step=status *' }).Count }
  $line = 'idle failed step=sign-in reason=The read of the AWS sign-in''s end did not end within 60 seconds.'
  $reached = Wait-Until $isHeld 60 $p
  $since = [DateTime]::UtcNow
  $passesAtStart = & $passes
  $checksAtStart = & $checks
  $said = Wait-Until { @(Read-SignInLog) -ccontains $line } 130 $p
  $seconds = ([DateTime]::UtcNow - $since).TotalSeconds
  $passesMore = (& $passes) - $passesAtStart
  $checksMore = (& $checks) - $checksAtStart
  $gone = Wait-Until { -not (& $isHeld) } 30 $p
  $recorded = Wait-Until { Test-ReadRecord } 30 $p
  Stop-Watch $p
  Add-SignInCheck ($reached -and $said -and $recorded -and $seconds -ge 50) 'A call that hangs is ended at the limit of 60 seconds, with one line and the record' -Plants 'si3-call-unbounded' -Why "Reached: $reached. Said: $said after $([int]$seconds) s. Record: $recorded. $(Get-LogReason)"
  Add-SignInCheck ($said -and $gone) 'Nothing of the program is left running' -Plants 'si3-call-unbounded' -Why "Said: $said. Gone: $gone."
  Add-SignInCheck ($passesMore -ge 10 -and $checksMore -ge 3) 'The passes and the proof check go on while the call hangs' -NoPlant 'no plant of the table runs the read on the loop' -Why "Passes: $passesMore. Checks: $checksMore."
} }

if (Test-Selected 'S11') { Invoke-SignInCase 'S11' {
  $read = Invoke-OneRead
  $calls = @(Read-AwsCalls)
  Add-SignInCheck ($read.Made -and $calls.Count -eq 3 -and $calls[0] -ceq $sourceStacks -and $calls[1] -ceq $regionSignedIn -and $calls[2] -ceq $listWest) 'The calls are these three, in order, with no --profile at list-sessions' -NoPlant 'the crate''s tests show it' -Why "Calls: $($calls -join '|')."
} }

if (Test-Selected 'S12') { Invoke-SignInCase 'S12' {
  $planted = 'arn:aws:iam::123456789012:user/planted-user'
  Set-Sessions @(Get-Entry (Get-WholeNow).AddDays(-85) (Get-WholeNow).AddDays(5) (',"sessionArn":"' + $planted + '","sessionId":"planted-session"'))
  $first = Invoke-OneRead
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.StateDir 'sign-in-read.json'))
  Set-StandFile 'list.err' "An error occurred (AccessDeniedException): $planted planted-session us-west-2`r`n"
  Set-StandFile 'list.exit' "254`r`n"
  $second = Invoke-OneRead
  $text = @(Read-SignInLog) -join '|'
  $found = @('123456789012', 'planted', 'arn:', 'us-west-2', $script:temp | Where-Object { $text.Contains($_) })
  Add-SignInCheck ($first.Made -and $second.Made -and @(Read-SignInLog).Count -eq 2 -and $found.Count -eq 0) 'No line holds an ARN, account, session, region, profile or path' -NoPlant 'the crate''s tests show it' -Why "Lines: $(@(Read-SignInLog).Count). Markers found: $($found.Count)."
} }

if (Test-Selected 'S13') { Invoke-SignInCase 'S13' {
  $base = Get-WholeNow
  $end = $base.AddDays(3)
  Set-Sessions @((Get-Entry $base.AddDays(-60) $end), (Get-Entry $base.AddDays(-1) $base.AddDays(70) -Status 'REVOKED'))
  Add-ReadCheck (Invoke-OneRead) @("sign-in ends at=$(Format-End $end) do=aws login --remote") $usualCalls 'A newer entry of another status is passed over, though it ends later' -NoPlant 'the crate''s tests show it'
} }

if (Test-Selected 'S14') { Invoke-SignInCase 'S14' {
  $base = Get-WholeNow
  Set-Sessions @((Get-Entry $base.AddDays(-60) $base.AddDays(3) -Status 'REVOKED'), (Get-Entry $base.AddDays(-1) $base.AddDays(5) -Status 'EXPIRED'))
  Add-ReadCheck (Invoke-OneRead) @('idle failed step=sign-in reason=aws signin list-sessions listed no active sign-in.') $usualCalls 'Entries of which none is ACTIVE are a failed read, never one that has ended' -NoPlant 'the crate''s tests show it'
} }
} finally {
  try {
    Restore-CaseEnvironment
    Stop-RunProcesses
    $leftBehind = @(Get-RunProcesses).Count
  } finally {
    # The run's folder goes whatever the steps above threw, and a throw from them still fails the file after it.
    Remove-KeeperRunHome
  }
}

$script:caseId = 'run'
if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status PASS }
else { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status FAIL -Reason "$leftBehind process(es) of this run were still running after the cleanup." }
# The count line of D144 C11 (keeper-common.ps1, Write-CaseLeftoverCount), once, before the summary line.
Write-CaseLeftoverCount
Exit-ConformanceRun
