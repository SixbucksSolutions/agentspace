#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md and docs/state.md document, with stand-ins for the operator, the lease CLI and ssh (programs outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE WAITING LEASES (v1.20-T01-S03, card #0680; D252 A1, A19). A keeper that watches asks `agentspace lease get <id>` for each live `pending`
# lease once a minute, on a thread of its own, and writes <state>\attention.log: one `waiting begun` line when a lease has waited 15 minutes and
# one `waiting over` line when it is ready or has ended. A `pending` lease that nobody touched for an hour is released whatever its host is or
# does, and whether or not `status -All` gives a report. These cases check behavior that a keeper before #0680 does not have, so they are
# expected to FAIL against such a keeper.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the keeper's own arguments
# unchanged: <program> -SshExe <stub> -Watch -IntervalSeconds 1 -MaxPasses <n> -IdleIntervalSeconds 2. Each runs with a throwaway USERPROFILE
# and state folder, and no host registry, so no holder is started. W2 alone writes one, with swimcoach's host in it, and names an -SshExe that
# does not exist, so each pass logs one `failed` line for its holder and starts nothing: the case counts passes by those lines. The three seams,
# AGENTSPACE_IDLE_OPERATOR_CMD, AGENTSPACE_IDLE_LEASE_CMD and AGENTSPACE_IDLE_SSH_CMD, name the stand-ins idle-operator-stub.cmd,
# idle-lease-stub.cmd and idle-ssh-stub.cmd, copied into the case's home. The lease stand-in records each `lease get` to get-calls.txt, a file of
# its own, since the keeper asks it beside the check that releases: it records each release to lease-calls.txt and order.txt, as before. A file
# get-<id>.err beside it is printed to stderr, get-<id>.exit is its exit code, and it hangs as at a release when the case put get-<id>.hang there.
#
# Cases (one result line per check, each named `keeper.md#waiting-leases (W<n>): <text> (plant <id>-<name>)`, or `(no plant: <why>)`):
#   W1  A pending lease made a minute ago: exactly one `lease get <id>`, no other program, no attention.log.
#   W2  The get hangs: at least 3 more passes run while it does.
#   W3  A lease pending for 20 minutes, its get with a warning line: one exact `waiting begun` line; a second keeper over the same state folder,
#       with a second lease of 20 minutes added, writes that lease's line and no second line for the first; a third, with the first lease ready,
#       writes one `waiting over` line and asks for the second lease alone.
#   W4  Leases pending for 10 and 14 minutes: no line for either. A third, of 20 minutes, has its line, which shows the look was made.
#   W5  A released, an unsatisfiable and a ready lease, then a pending one: the pending one alone is asked for.
#   W6  A lease pending for 65 minutes is released and one of 55 minutes is kept, with `status -All` failing: its `alive acted` line, exact,
#       then the `idle failed step=status` line.
#   W7  The keeper ends by -MaxPasses while the get hangs: exit 0 well inside the 60 seconds, nothing of the stand-in left, no line.
#   W8  Two gets of one lease come 55 seconds or more apart, and a lease is said once over two looks.
#
# Timing: every wait is on what a case checks for, with a deadline, never a fixed sleep. Where a case shows that a line was NOT written, it waits
# for a line that the same look writes for another lease, listed after it (W3, W4, W8). W1 and W5 count the calls of a keeper that ended by
# -MaxPasses. A keeper's end cuts a look short, so W7 judges only a keeper whose look reached the get, and tries once more, with 35 passes in
# place of 15, when the keeper ended before it. W8 runs about 65 seconds, since the minute between two looks is what it shows.
#
# Gaps: what no line of this file asserts, each with its reason.
#   - `no-board` and `unreadable`: `no-board` needs a host with no board connection for 15 minutes, and `unreadable` 15 minutes of checks, so
#     both are the keeper crate's own tests, over a clock that the test moves (waiting_tests.rs, idle_tests.rs).
#   - The edge at 900 seconds, the reasons but a warning line, the 240 seconds of a holder, the 300 seconds between two `status -All`, a torn
#     line, a log that cannot be read or written, a panic and a thread that cannot be started: the crate's own tests.
#   - A lease that ends between two gets of one look: a stand-in cannot write leases.json safely while the keeper reads it, so the crate's own
#     test shows it.
#   - The bytes of attention.log (no byte order mark, one LF): the line form is asserted.
#
# THE PLANT TABLE is conformance\keeper\waiting-plants.md, each plant one patch in conformance\keeper\plants\patches\.
#
# What it touches: the same as test-keeper.ps1 (conformance/keeper/keeper-common.ps1): a throwaway folder per case under $env:TEMP, the
# harness's child environment for it on every process, and only processes this run started, each stopped by a checked PID. The real
# %USERPROFILE%\.agentspace, ~/.ssh, ssh.exe, the keeper task and the box are never read, written, listed or hashed, and no AWS call is made.
# Every write and delete goes through Assert-ConformancePath at the call.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary line; exit 0 when every check
# passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-unmet-keeper-waiting.ps1 [-Case <wildcard>]
param([string]$Case = '*')
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED keeper.md#waiting-leases: The keeper specified is a Windows keeper; this host is not Windows.'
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
$script:spec = 'keeper.md#waiting-leases'
$script:caseHome = $null
$script:stand = $null
$timeRx = '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ'

function Test-Selected([string]$Id) { $Id -like $Case }

# A message without the real profile's path or this run's folder: an error's text is masked like output.
function Format-Masked([string]$Message) { ConvertTo-ConformanceMasked ($Message.Replace($script:temp, '<run>')) }

# One result, named for the spec section and the case it enforces.
function Add-WaitCheck([bool]$Ok, [string]$CheckText, [string[]]$Plants = @(), [string]$NoPlant = '', [string]$Why = '') {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  $name = "$($script:spec) ($($script:caseId)): $CheckText $tag"
  if ($Ok) { Write-ConformanceResult -Name $name -Status PASS; return }
  if (-not $Why) { $Why = 'The check did not hold.' }
  Write-ConformanceResult -Name $name -Status FAIL -Reason (Format-Masked $Why)
}

function Format-WaitTime([DateTime]$T) { $T.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $ci) }
# The current second, whole.
function Get-WholeNow { $n = [DateTime]::UtcNow; [DateTime]::new($n.Ticks - ($n.Ticks % 10000000), [DateTimeKind]::Utc) }

# ---- The stand-ins ----

function Set-StandFile([string]$Name, [string]$Content) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir $Name)), $Content, [Text.UTF8Encoding]::new($false))
}

# What status -All prints to stderr for one running linux/arm64 host.
function Get-RunningReport([string]$Project) {
  (@("Host      $Project (agentspace-host-$Project), ready", 'Instance  standin', 'State     running', 'Type      standin', 'Disk      standin', 'SSM       -', 'Leases    1 live') -join "`n") + "`n"
}

# Copies the three stand-ins into the case's home and names them through the three seams.
function New-WaitStandIns {
  $dir = Join-Path $script:caseHome.UserProfile 'idle-standins'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  foreach ($n in 'idle-operator-stub.cmd', 'idle-lease-stub.cmd', 'idle-ssh-stub.cmd') {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $n) -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir $n))
  }
  $s = [pscustomobject]@{ Dir = $dir; Operator = (Join-Path $dir 'idle-operator-stub.cmd'); Lease = (Join-Path $dir 'idle-lease-stub.cmd'); Ssh = (Join-Path $dir 'idle-ssh-stub.cmd') }
  foreach ($f in $s.Operator, $s.Lease, $s.Ssh) { if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw 'A stand-in was not copied into the home.' } }
  Set-CaseEnvironment @{ AGENTSPACE_IDLE_OPERATOR_CMD = $s.Operator; AGENTSPACE_IDLE_LEASE_CMD = $s.Lease; AGENTSPACE_IDLE_SSH_CMD = $s.Ssh }
  $script:stand = $s
  Set-StandFile 'status-all.txt' (Get-RunningReport 'p')
}

function Set-Hang([string]$Name) { Set-StandFile "$Name.hang" "hang`n" }
# Whether the stand-in that hangs, or a program it started, still runs: each holds held.txt open, so an open that shares nothing is refused.
function Test-StandHeld {
  $heldFile = Join-Path $script:stand.Dir 'held.txt'
  if (-not (Test-Path -LiteralPath $heldFile)) { return $false }
  try { $fs = [IO.File]::Open($heldFile, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None); $fs.Dispose(); $false } catch [IO.FileNotFoundException] { $false } catch { $true }
}

# ---- Fixtures ----

# A lease record, made -Minutes before now (its proof), ready, pending, released or unsatisfiable (docs/state.md; docs/lease-api.md).
function New-WaitRecord([string]$Letter, [string]$Project = 'p', [ValidateSet('ready', 'pending', 'released', 'unsatisfiable')][string]$State = 'pending', [int]$Minutes = 1) {
  $r = [ordered]@{ id = Get-TestId $Letter; project = $Project; state = $State; platform = 'linux/arm64'; profile = 'agent-linux'; size = 'm'; ttl_seconds = 28800 }
  $r['created_at'] = Format-WaitTime ([DateTime]::UtcNow.AddMinutes(-$Minutes))
  if ($State -eq 'ready' -or $State -eq 'released') { $r['expires_at'] = Format-WaitTime ([DateTime]::UtcNow.AddHours(8)) }
  if ($State -eq 'released') { $r['released_at'] = '2026-11-17T09:00:00Z' }
  if ($State -eq 'ready') { $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-0000000$Letter"; user = 'ubuntu' } }
  if ($State -eq 'unsatisfiable') { $r['reasons'] = @([ordered]@{ code = 'unsupported_size'; message = 'A made-up reason.' }) }
  $r
}

# ---- Reading what a case left ----

# A file of the stand-ins' or of the state folder, read sharing read, write and delete, as its lines; none when it does not exist.
function Read-SharedLines([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path)) { return }
  try {
    $fs = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $content = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  $content -split "`r?`n" | Where-Object { $_ -ne '' }
}
function Read-Attention { Read-SharedLines (Join-Path $script:caseHome.StateDir 'attention.log') }
function Read-IdleLines { Read-SharedLines (Join-Path $script:caseHome.StateDir 'idle.log') }

# The calls a stand-in recorded to -File: each has At, the local time of day in seconds, and Args, the arguments as one text with the quotes of
# cmd taken off (no argument of a lease call holds a space). A line that is not a record of a call gives Args '?'.
function Read-StandCalls([string]$File) {
  foreach ($l in @(Read-SharedLines (Join-Path $script:stand.Dir $File))) {
    if ($l -cmatch '\A(?:(?:op|cli|ssh)\s+)?\s*(\d{1,2}):(\d\d):(\d\d)[.,](\d\d)\s(.*)\z') {
      [pscustomobject]@{ At = ([int]$Matches[1] * 3600 + [int]$Matches[2] * 60 + [int]$Matches[3] + [int]$Matches[4] / 100.0); Args = $Matches[5].Replace('"', '').TrimEnd() }
    } else { [pscustomobject]@{ At = 0.0; Args = '?' } }
  }
}
# The arguments of each `lease get` call, in order, joined by |.
function Get-Gets { @(Read-StandCalls 'get-calls.txt' | ForEach-Object Args) }
function Get-GetJoin { (@(Get-Gets)) -join '|' }
function Get-ExpectedGet([string[]]$Letters) { (@($Letters | ForEach-Object { "lease get $(Get-TestId $_)" })) -join '|' }
# Seconds from one local time of day to another, across midnight.
function Get-SecondsBetween([double]$From, [double]$To) { (($To - $From) % 86400 + 86400) % 86400 }

# A line of attention.log without its time, or '' for a line that does not begin with one.
function Get-AttentionText([string]$Line) { if ($Line -cmatch "\A$timeRx (.*)\z") { $Matches[1] } else { '' } }
function Get-AttentionTexts { @(Read-Attention | ForEach-Object { Get-AttentionText $_ }) }
# The text of a line, without its time, for the lease of -Letter and project -Project.
function Get-ExpectedLine([string]$Edge, [string]$Letter, [string]$Reason, [string]$Project = 'p') {
  "waiting $Edge lease=$(Get-TestId $Letter) project=$Project host=$Project reason=$Reason"
}
# Whether every line's time is a time between -From and now, give or take two seconds.
function Test-LineTimes([string[]]$Lines, [DateTime]$From) {
  foreach ($l in $Lines) {
    if ($l -cnotmatch "\A($timeRx) ") { return $false }
    $t = [DateTime]::ParseExact($Matches[1], "yyyy-MM-dd'T'HH:mm:ss'Z'", $ci, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
    if ($t -lt $From.AddSeconds(-2) -or $t -gt [DateTime]::UtcNow.AddSeconds(2)) { return $false }
  }
  $true
}

# The last lines of attention.log, for a reason, masked like any output.
function Get-AttentionReason {
  $l = @(Read-Attention)
  if ($l.Count -eq 0) { return "attention.log holds no line; gets recorded: $(@(Get-Gets).Count)." }
  'attention.log ends: ' + (($l | Select-Object -Last 4) -join ' | ')
}

# ---- The keeper ----

function Start-WaitKeeper([int]$Passes, [string]$Tag = 'watch') {
  Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', "$Passes", '-IdleIntervalSeconds', '2') $stub -Tag $Tag
}

# Makes each pass log one line and hold nothing (test-unmet-keeper-idle.ps1, Start-CountingKeeper).
function Start-CountingKeeper([int]$Passes) {
  $dir = Join-Path $script:caseHome.UserProfile '.agentspace'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir 'hosts.json')), $script:boxRegistryJson + "`n", [Text.UTF8Encoding]::new($false))
  $missing = Join-Path $script:caseHome.UserProfile 'no-ssh.cmd'
  Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', "$Passes", '-IdleIntervalSeconds', '2', '-BackoffBaseSeconds', '1', '-BackoffMaxSeconds', '1') $missing
}
function Get-PassCount { @((Read-LogLines) | Where-Object { $_ -cmatch '\A\S+ failed lease=[0-9a-f]{8}-' }).Count }

function Add-WaitExit($Code) {
  Add-WaitCheck ($Code -eq 0) 'The keeper ends after its passes with exit 0' -NoPlant 'no plant of the table changes an exit code' -Why "The exit code was $Code (-999 means it did not end in time)."
}

function Add-WaitTripwires {
  $a = Get-KeeperTripwireStarts 'aws'; $s = Get-KeeperTripwireStarts 'ssh'; $scp = Get-KeeperTripwireStarts 'scp'
  Add-WaitCheck ($a -eq 0 -and $s -eq 0 -and $scp -eq 0) 'No aws, ssh or scp stand-in was started' -NoPlant 'the three seams name stand-ins, and no plant changes that' -Why "Starts: aws $a, ssh $s, scp $scp."
}

# One case: a fresh state folder and home with the harness's child environment, the stand-ins, the leases file with no lease, the body,
# and a cleanup of every process the case started.
function Invoke-WaitCase([string]$Id, [scriptblock]$Body) {
  $script:caseId = $Id
  $script:caseHome = New-CaseHome
  try {
    New-WaitStandIns
    Write-Leases @()
    & $Body
  } catch {
    Add-WaitCheck $false 'No unexpected error' -NoPlant 'an error of the check is no outcome of a plant' -Why "An error stopped the case: $($_.Exception.Message)"
  } finally { Stop-RunProcesses }
}

$warned = "The lease's host is not ready: a made-up cause."
$noReason = 'The lease gives no reason yet.'

  # W1. A young pending lease is asked for and nothing is said.
  if (Test-Selected 'W1') { Invoke-WaitCase 'W1' {
    Write-Leases @(New-WaitRecord 'a')
    $p = Start-WaitKeeper 8
    $code = Wait-Watch $p 120
    Add-WaitExit $code
    Add-WaitCheck ((Get-GetJoin) -ceq (Get-ExpectedGet 'a')) 'The keeper asks lease get <id> for the pending lease, once in eight seconds' -NoPlant 'the crate''s tests show how often' -Why "Gets recorded: $(@(Get-Gets).Count)."
    $others = @(Read-StandCalls 'order.txt').Count
    Add-WaitCheck ($others -eq 0) 'No other program is started: no release, no status and no ssh' -NoPlant 'no plant of the table starts one for a young lease' -Why "Other calls recorded: $others."
    Add-WaitCheck (@(Read-Attention).Count -eq 0 -and @(Read-IdleLines).Count -eq 0) 'No line is written to attention.log or idle.log' -NoPlant 'no plant of the table says a lease of a minute' -Why (Get-AttentionReason)
    Add-WaitTripwires
  } }

  # W2. The get hangs: the passes go on. swimcoach's ready lease is what each pass logs a line for.
  if (Test-Selected 'W2') { Invoke-WaitCase 'W2' {
    Write-Leases @((New-WaitRecord 'a' -Project 'swimcoach' -State 'ready'), (New-WaitRecord 'b' -Project 'swimcoach'))
    Set-Hang "get-$(Get-TestId 'b')"
    $p = Start-CountingKeeper 60
    $held = Wait-Until { Test-StandHeld } 60 $p
    Add-WaitCheck $held 'The lease get is under way' -NoPlant 'the case''s setup' -Why "Gets recorded: $(@(Get-Gets).Count)."
    $before = Get-PassCount
    $more = Wait-Until { (Get-PassCount) -ge ($before + 3) } 40 $p
    $still = Test-StandHeld
    Add-WaitCheck ($held -and $more -and $still) 'At least 3 more passes run while the get hangs: a look holds no pass' -Plants 'kw1-look-on-the-loop' -Why "Passes at the hang: $before; now: $(Get-PassCount); the get still runs: $still."
    Stop-Watch $p
    Add-WaitTripwires
  } }

  # W3. A lease of 20 minutes is said once, by one keeper, and is over when it is ready.
  if (Test-Selected 'W3') { Invoke-WaitCase 'W3' {
    $from = [DateTime]::UtcNow
    $first = New-WaitRecord 'a' -Minutes 20
    Write-Leases @($first)
    Set-StandFile "get-$(Get-TestId 'a').err" "agentspace lease get: warning: $warned`n"
    $p = Start-WaitKeeper 60
    $seen = Wait-Until { @(Read-Attention).Count -ge 1 } 40 $p
    Stop-Watch $p
    $lineA = Get-ExpectedLine 'begun' 'a' $warned
    $lines = @(Read-Attention)
    Add-WaitCheck ($seen -and (@(Get-AttentionTexts) -join '|') -ceq $lineA -and (Test-LineTimes $lines $from)) 'attention.log holds the one line: waiting begun with the lease, its project and host, and the get''s warning' -NoPlant 'no plant of the table changes a line''s form' -Why (Get-AttentionReason)

    # The second keeper, with a second old lease listed after the first: its line shows that the look went through the first.
    $second = New-WaitRecord 'c' -Project 'q' -Minutes 20
    Write-Leases @($first, $second)
    $p2 = Start-WaitKeeper 60 -Tag 'watch2'
    $seen2 = Wait-Until { @(Get-AttentionTexts | Where-Object { $_.Contains((Get-TestId 'c')) }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    $lineC = Get-ExpectedLine 'begun' 'c' $noReason 'q'
    Add-WaitCheck ($seen2 -and (@(Get-AttentionTexts) -join '|') -ceq "$lineA|$lineC") 'A keeper started again says the new lease and does not say the first a second time' -Plants 'kw2-said-again', 'kw3-restart-forgets' -Why (Get-AttentionReason)

    # The third: the first lease is ready.
    $ready = New-WaitRecord 'a' -State 'ready' -Minutes 20
    Write-Leases @($ready, $second)
    $getsBefore = @(Get-Gets).Count
    $p3 = Start-WaitKeeper 60 -Tag 'watch3'
    $seen3 = Wait-Until { @(Get-AttentionTexts | Where-Object { $_.StartsWith('waiting over ', [StringComparison]::Ordinal) }).Count -ge 1 } 40 $p3
    Stop-Watch $p3
    $over = Get-ExpectedLine 'over' 'a' 'The lease is ready.'
    Add-WaitCheck ($seen3 -and (@(Get-AttentionTexts) -join '|') -ceq "$lineA|$lineC|$over" -and (Test-LineTimes @(Read-Attention) $from)) 'One waiting over line follows, The lease is ready.' -Plants 'kw2-said-again', 'kw3-restart-forgets', 'kw8-no-over' -Why (Get-AttentionReason)
    $gets = @(Get-Gets | Select-Object -Skip $getsBefore)
    Add-WaitCheck (($gets -join '|') -ceq (Get-ExpectedGet 'c')) 'The third keeper asks for the pending lease alone, not for the ready one' -Plants 'kw5-ended-lease-asked' -Why "Gets of the third keeper: $($gets.Count)."
    Add-WaitTripwires
  } }

  # W4. Ten and fourteen minutes say nothing. The lease of 20 minutes, listed last, shows that the look was made.
  if (Test-Selected 'W4') { Invoke-WaitCase 'W4' {
    Write-Leases @((New-WaitRecord 'a' -Minutes 10), (New-WaitRecord 'b' -Project 'q' -Minutes 14), (New-WaitRecord 'c' -Project 'r' -Minutes 20))
    $p = Start-WaitKeeper 60
    $seen = Wait-Until { @(Get-AttentionTexts | Where-Object { $_.Contains((Get-TestId 'c')) }).Count -ge 1 } 40 $p
    Stop-Watch $p
    Add-WaitCheck ($seen -and (@(Get-AttentionTexts) -join '|') -ceq (Get-ExpectedLine 'begun' 'c' $noReason 'r')) 'No line for a lease pending 10 minutes, nor 14: the lease of 20 minutes has the only line' -Plants 'kw4-waiting-at-14-minutes' -Why (Get-AttentionReason)
    Add-WaitCheck ((Get-GetJoin) -ceq (Get-ExpectedGet 'a', 'b', 'c')) 'All three are asked for, in the file''s order' -NoPlant 'no plant of the table passes a pending lease by' -Why "Gets recorded: $(@(Get-Gets).Count)."
    Add-WaitTripwires
  } }

  # W5. Only a pending lease is asked for. The pending one is listed last, so its get shows that the others were passed by.
  if (Test-Selected 'W5') { Invoke-WaitCase 'W5' {
    Write-Leases @((New-WaitRecord 'a' -State 'released'), (New-WaitRecord 'b' -State 'unsatisfiable'), (New-WaitRecord 'c' -State 'ready'), (New-WaitRecord 'd'))
    $p = Start-WaitKeeper 8
    $code = Wait-Watch $p 120
    Add-WaitExit $code
    Add-WaitCheck ((Get-GetJoin) -ceq (Get-ExpectedGet 'd')) 'No lease get for a released, an unsatisfiable or a ready lease: the pending one alone is asked for' -Plants 'kw5-ended-lease-asked' -Why "Gets recorded: $(@(Get-Gets).Count)."
    Add-WaitCheck (@(Read-Attention).Count -eq 0) 'Nothing is said of them' -NoPlant 'none has waited' -Why (Get-AttentionReason)
    Add-WaitTripwires
  } }

  # W6. The pending lease of 65 minutes is released though status -All fails; the one of 55 minutes is kept. Project q's ready lease of 2 hours
  # is what makes the check run status -All.
  if (Test-Selected 'W6') { Invoke-WaitCase 'W6' {
    $old = New-WaitRecord 'a' -Minutes 65
    Write-Leases @($old, (New-WaitRecord 'b' -Minutes 55), (New-WaitRecord 'c' -Project 'q' -State 'ready' -Minutes 120))
    Set-StandFile 'status-all.exit' "2`n"
    $p = Start-WaitKeeper 60
    $seen = Wait-Until { @(Read-IdleLines).Count -ge 2 } 40 $p
    $lines = @(Read-IdleLines)
    $calls = @(Read-StandCalls 'order.txt')
    $releases = @(Read-StandCalls 'lease-calls.txt')
    Stop-Watch $p
    $texts = @($lines | Select-Object -First 2 | ForEach-Object { Get-AttentionText $_ })
    $want = @("alive acted project=p platform=linux/arm64 last=$($old['created_at']) released=1 of=1", 'idle failed step=status reason=status -All exited 2.')
    Add-WaitCheck ($seen -and ($texts -join '|') -ceq ($want -join '|')) 'The lines are alive acted for the lease of 65 minutes, released=1 of=1, then idle failed step=status' -Plants 'kw6-young-pending-released', 'kw7-pending-waits-for-status' -Why ('idle.log begins: ' + ($texts -join ' | '))
    $ofOld = "lease release $(Get-TestId 'a') --silent-hour"
    $first = if ($calls.Count -ge 1) { $calls[0].Args } else { '' }
    Add-WaitCheck ($releases.Count -ge 1 -and @($releases | Where-Object { $_.Args -cne $ofOld }).Count -eq 0 -and $first -ceq $ofOld) 'The lease of 65 minutes is released before status -All, and the one of 55 minutes never' -Plants 'kw6-young-pending-released', 'kw7-pending-waits-for-status' -Why "Releases: $($releases.Count); calls: $($calls.Count)."
    Add-WaitTripwires
  } }

  # W7. The keeper's end with a get under way ends it at once.
  if (Test-Selected 'W7') { Invoke-WaitCase 'W7' {
    $p = $null
    $held = $false
    foreach ($passCount in 15, 35) {
      if ($passCount -ne 15) {
        Stop-RunProcesses
        $script:caseHome = New-CaseHome
        New-WaitStandIns
      }
      Write-Leases @(New-WaitRecord 'a')
      Set-Hang "get-$(Get-TestId 'a')"
      $p = Start-WaitKeeper $passCount
      $held = Wait-Until { Test-StandHeld } 60 $p
      if ($held -or -not $p.HasExited -or $p.ExitCode -ne 0) { break }
    }
    Add-WaitCheck $held 'The lease get is under way' -NoPlant 'the case''s setup' -Why "Gets recorded: $(@(Get-Gets).Count)."
    $code = Wait-Watch $p 180
    $calls = @(Read-StandCalls 'get-calls.txt')
    $took = if ($code -ne -999 -and $calls.Count -ge 1) { Get-SecondsBetween $calls[0].At $p.ExitTime.TimeOfDay.TotalSeconds } else { -1 }
    Add-WaitCheck ($held -and $code -eq 0 -and $took -ge 0 -and $took -lt 45) 'The keeper ends with exit 0, well inside the 60 seconds of lease get' -Plants 'kw1-look-on-the-loop' -Why "The exit code was $code (-999 means it did not end in time), $([Math]::Round($took, 1)) seconds after the call."
    Add-WaitCheck ($held -and (Wait-Until { -not (Test-StandHeld) } 15)) 'Nothing of the get is left: the stand-in and the program it started have ended' -NoPlant 'the job ends them with the keeper, whatever a plant does' -Why 'The stand-in''s file is still held open 15 seconds after the keeper''s end.'
    Add-WaitCheck ($held -and $calls.Count -eq 1 -and @(Read-Attention).Count -eq 0 -and @(Read-IdleLines).Count -eq 0) 'No other get is made and no line is written' -NoPlant 'no plant of the table says a lease of a minute' -Why "Gets: $($calls.Count); idle.log lines: $(@(Read-IdleLines).Count)."
    Add-WaitTripwires
  } }

  # W8. The second look comes a minute after the first. Lease b is 30 seconds short of 15 minutes at the start, so it is said by the second
  # look, which also shows that the second look went through lease a without saying it again.
  if (Test-Selected 'W8') { Invoke-WaitCase 'W8' {
    $a = New-WaitRecord 'a' -Minutes 20
    $b = New-WaitRecord 'b' -Project 'q'
    $b['created_at'] = Format-WaitTime ([DateTime]::UtcNow.AddSeconds(-870))
    Write-Leases @($a, $b)
    $p = Start-WaitKeeper 200
    $seen = Wait-Until { @(Get-AttentionTexts | Where-Object { $_.Contains((Get-TestId 'b')) }).Count -ge 1 } 150 $p
    $lines = @(Read-Attention)
    $gets = @(Read-StandCalls 'get-calls.txt' | Where-Object { $_.Args -ceq "lease get $(Get-TestId 'a')" })
    Stop-Watch $p
    $gap = if ($gets.Count -ge 2) { Get-SecondsBetween $gets[0].At $gets[1].At } else { -1 }
    Add-WaitCheck ($gap -ge 55 -and $gap -lt 43200) 'Two gets of one lease come 55 seconds or more apart' -NoPlant 'the crate''s tests show how often' -Why "Gets of the first lease: $($gets.Count); seconds between the first two: $([Math]::Round($gap, 2))."
    $want = @((Get-ExpectedLine 'begun' 'a' $noReason), (Get-ExpectedLine 'begun' 'b' $noReason 'q'))
    $texts = @($lines | ForEach-Object { Get-AttentionText $_ })
    $apart = $false
    if ($lines.Count -eq 2) { $apart = ((Get-LogTime $lines[1]) - (Get-LogTime $lines[0])).TotalSeconds -ge 55 }
    Add-WaitCheck ($seen -and ($texts -join '|') -ceq ($want -join '|') -and $apart) 'The first lease is said once over two looks, and the second at the look that finds it 15 minutes old' -Plants 'kw2-said-again', 'kw4-waiting-at-14-minutes' -Why (Get-AttentionReason)
    Add-WaitTripwires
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
