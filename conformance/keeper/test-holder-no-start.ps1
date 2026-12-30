#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md documents, with a stand-in for ssh (a program outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE BOARD'S CONNECTION NEVER STARTS A HOST (E1.20-T01-S04, card #0681 and #0563; D252 A10; docs/keeper.md, "Starting a holder", "Streams and
# environment", "Watching", "A keeper's own lines" and "The holder's log"). Every holder is started with AGENTSPACE_NO_START=1. A holder whose
# ProxyCommand says that the host is not running, and that this connection may not start it, is no failure: the keeper says once that the host
# waits, and tries again at every pass, with no hold-off and no count, until a holder stays up. A keeper older than E1.20-T01-S04 fails N1
# to N6, and passes N7 and N8, which show what stays.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the keeper's own arguments
# unchanged: <program> -SshExe <stub> [-Now ...] [-Watch ...]. The stand-in is conformance\keeper\ssh-no-start-stub.cmd, copied into the case's
# own state folder, which the case tells what to do through files beside it (the stub's own header). The words it prints are those of the
# ProxyCommand (docs/operator.md, "A host starts only for a live lease"). No ssh is run and nothing connects anywhere. Each try is one start
# of the stub, which counts itself and says whether it was given the variable; its file's creation time is the try's.
#
# A first try MAY log `started`, `lost` or the `failed` line of a holder that exited at once before the `waiting` line, since it is how the
# refusal is found. It MUST NOT log a `backoff` or a `grace` line, and after the `waiting` line a try logs nothing.
#
# Cases (one result line per check, each named `keeper.md#<section> (N<n>): <text> (plant <id>-<name>)`, or `(no plant: <why>)`):
#   N1   The holder is started with AGENTSPACE_NO_START=1: by a one-pass run and by a keeper, each with 0 for it in its own environment.
#   N2   A holder refused again and again, ending at once and ending after a second: one `waiting` line, byte for byte, at least 4 tries after
#        the first, none later than the interval and a margin though the grace and the backoff are far longer, and no other line meanwhile.
#   N3   Then the host is up: the next try holds, one `started` line and then `kept` lines. The refusals are not counted: a later fast
#        failure waits the backoff's base.
#   N4   A later refusal, after a proven holder's end and its grace, begins a new wait with a second `waiting` line.
#   N5   A try that ends for another reason while the host waits gets today's hold-off.
#   N6   The lease is released while the host waits: no holder is started any more and nothing more of the wait is logged. A later lease that
#        is refused begins a new wait.
#   N7   A proven holder that ends without the refusal still gets the grace.
#   N8   A one-pass run whose holder is refused at once logs its one `failed` or `started` line as before, and no `waiting` line.
#
# THE PLANTS, one edit each of the keeper or its launcher. A result line carries the ids of those it MUST fail on:
#   nb1-env-missing          The holder's environment is given no AGENTSPACE_NO_START.
#   nb2-refusal-is-failure   A refused holder is a fast failure as any other: counted, with the backoff, and no wait.
#   nb3-refusal-gets-grace   A refused holder's end sets the release grace.
#   nb4-line-each-try        The `waiting` line is written at every refused try, not once for the wait.
#   nb5-started-unsaid       The holder that ends the wait gets no `started` line.
#   nb6-wait-never-ends      A host that waits stays waiting: no later holder, and no release, ends the wait.
#
# What it touches: the same as test-keeper.ps1 (conformance/keeper/keeper-common.ps1): a throwaway folder per case under $env:TEMP, the
# harness's child environment for it on every process, and only processes this run started, each stopped by a checked PID. The real
# %USERPROFILE%\.agentspace, ~/.ssh, ssh.exe, keeper task and box are never read, written, listed or hashed, no AWS call is made, and nothing
# here stops a process this run did not start. The stub reads one variable of the logon environment it is given, AGENTSPACE_NO_START, and
# writes only yes or no.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary line; exit 0 when every check
# passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-holder-no-start.ps1 [-Case <wildcard>]
param([ValidateSet('None', 'Box', 'Both')][string]$Registry = 'Both', [string]$Case = '*')

$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED keeper.md#where-it-runs: The keeper specified is a Windows keeper; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

. (Join-Path $PSScriptRoot 'keeper-common.ps1')
Initialize-KeeperRegistryMode $Registry $PSCommandPath $PSBoundParameters

# Resolved before the first case, which strips AGENTSPACE_* from the environment.
$keeperCmd = Resolve-KeeperProgram
if (-not $keeperCmd -or -not (Test-Path -LiteralPath $keeperCmd -PathType Leaf)) {
  Write-ConformanceResult -Name 'keeper.md#command-line: The program that AGENTSPACE_KEEPER_CMD names exists' -Status FAIL -Reason $(if ($keeperCmd) { "$(ConvertTo-ConformanceMasked $keeperCmd) is not a file." } else { 'Neither the variable nor its default names a program.' })
  Exit-ConformanceRun
}

# The run's folder is made inside this try, with everything after it down to the closing finally, so that the
# finally removes it whatever throws (D144 C10, #0391). The lines between are not indented, to keep the diff small.
try {
Initialize-KeeperRun

$farFuture = '2099-01-01T00:00:00Z'
$time = '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ '
$waitingLine = $time + "waiting host=swimcoach reason=The host is not running, and the board's connection does not start it\.\z"
$holdOffLine = $time + '(grace|backoff) seconds='
# The most seconds between two tries of a waiting host: the interval of 5 and a margin for a start, far under the grace and the backoff.
$maxGap = 20
$script:caseId = ''
$script:standDir = $null

# One result, named for the spec section and the case, with the plants it MUST fail on.
function Add-Check([bool]$Ok, [string]$CheckText, [string[]]$Plants = @(), [string]$NoPlant = '', [string]$Why = '', [string]$Section = 'watching') {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  $name = "keeper.md#$Section ($($script:caseId)): $CheckText $tag"
  if ($Ok) { Write-ConformanceResult -Name $name -Status PASS; return }
  if (-not $Why) { $Why = 'The check did not hold.' }
  Write-ConformanceResult -Name $name -Status FAIL -Reason (ConvertTo-ConformanceMasked $Why)
}

# -Case is a wildcard on a case's ID.
function Test-Selected([string]$Id) { $Id -like $Case }

# One case: a fresh state folder and home folder, with the harness's child environment for them (-Environment adds to it), a copy of the
# stand-in in the state folder, the body, and a cleanup of every process the case started, in a finally.
function Invoke-NsCase([string]$Id, [scriptblock]$Body, [hashtable]$Environment = @{}) {
  if (-not (Test-Selected $Id)) { return }
  $null = New-CaseHome $Environment
  $script:caseId = $Id
  try {
    $script:standDir = Join-Path $env:AGENTSPACE_STATE_DIR 'nostart'
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $script:standDir) | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'ssh-no-start-stub.cmd') -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:standDir 'ssh-no-start-stub.cmd'))
    & $Body
  } catch { Add-Check $false 'No unexpected error' -NoPlant 'an error of the check is no outcome of a plant' -Why "An error stopped the case: $($_.Exception.Message)" } finally { Stop-RunProcesses }
}

# Puts a file beside the stand-in, whole: it is written under another name and renamed into place.
function Set-StandFile([string]$Name) {
  $whole = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:standDir "$Name.tmp")
  [IO.File]::WriteAllText($whole, "x`r`n", [Text.UTF8Encoding]::new($false))
  [IO.File]::Move($whole, (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:standDir $Name)), $true)
}
function Remove-StandFile([string]$Name) {
  $p = Join-Path $script:standDir $Name
  if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path $p) -Force }
}

# Every try so far, in order: its number, when its file was made, and what it says of the variable ('' while it is being written).
function Get-Tries {
  @(Get-ChildItem -LiteralPath $script:standDir -Filter 'try-*.txt' -File | ForEach-Object {
      [pscustomobject]@{ N = [int]($_.BaseName -replace '^try-', ''); At = $_.CreationTimeUtc; Says = [string](@(Read-ConformanceLines -Path $_.FullName) | Select-Object -First 1) }
    } | Sort-Object N)
}
function Get-TryCount { @(Get-Tries).Count }
# The tries that have said whether they were given the variable. The keeper can be done with a start before the stand-in has written it.
function Get-ToldTries { @(Get-Tries | Where-Object { $_.Says -cne '' }) }

# The last lines of board-holder.log, for a reason. Read-LogLines gives its lines as one array, so it is assigned and never piped.
function Get-LogReason {
  $log = Read-LogLines
  'The log ends: ' + (($log | Select-Object -Last 4) -join ' | ')
}
function Get-LineAt([int]$Index) { if ($Index -ge 0) { (Read-LogLines)[$Index] } else { '' } }
function Find-LineAfter([int]$From, [string]$Pattern) {
  $log = Read-LogLines
  for ($i = $From + 1; $i -lt $log.Count; $i++) { if ($log[$i] -cmatch $Pattern) { return $i } }
  -1
}
function Wait-LineAfter([int]$From, [string]$Pattern, $KeeperProcess, [int]$Seconds = 90) {
  [void](Wait-Until { (Find-LineAfter $From $Pattern) -ge 0 } $Seconds $KeeperProcess)
  Find-LineAfter $From $Pattern
}
# The lines after $From, as an array that MAY be empty.
function Get-LinesAfter([int]$From) {
  $log = Read-LogLines
  , @(for ($i = $From + 1; $i -lt $log.Count; $i++) { $log[$i] })
}
function Get-WaitingCount { $log = Read-LogLines; @($log | Where-Object { $_ -cmatch $waitingLine }).Count }
# Waits until $Count tries have been made.
function Wait-Tries([int]$Count, $KeeperProcess, [int]$Seconds = 150) { Wait-Until { (Get-TryCount) -ge $Count } $Seconds $KeeperProcess }

# One pass of the keeper with the stand-in as its -SshExe: its exit code, or -999 when it did not end in time.
function Invoke-KeeperNs([string]$At) {
  $p = Start-KeeperProcess @('-SshExe', (Join-Path $script:standDir 'ssh-no-start-stub.cmd'), '-Now', $At) 'keeper'
  if (-not $p.WaitForExit(180000)) { Stop-OwnTree -Roots $p; return -999 }
  $p.ExitCode
}

# Writes the ready lease and starts a keeper over it with the stand-in as its -SshExe. -FastFailureSeconds 600 makes every holder unproven,
# so that a wrong hold-off shows.
function Start-NsKeeper([int]$Interval = 3, [int]$Grace = 60, [int]$Base = 60, [int]$Max = 60, [int]$FastFailure = 600) {
  Write-Leases @((New-ReadyRecord 'a' $farFuture))
  Start-Watch @('-IntervalSeconds', "$Interval", '-MaxPasses', '400', '-BackoffBaseSeconds', "$Base", '-BackoffMaxSeconds', "$Max",
    '-FastFailureSeconds', "$FastFailure", '-ReleaseGraceSeconds', "$Grace") (Join-Path $script:standDir 'ssh-no-start-stub.cmd')
}

# The `waiting` line of a keeper whose holders are refused. Gives its index, or -1 with a FAIL line.
function Wait-Waiting($KeeperProcess, [int]$From = -1, [string[]]$Plants = @('nb2-refusal-is-failure')) {
  $i = Wait-LineAfter $From $waitingLine $KeeperProcess 90
  Add-Check ($i -ge 0) "A refused holder makes the keeper write ""waiting host=swimcoach reason=The host is not running, and the board's connection does not start it.""" -Plants $Plants -Why (Get-LogReason)
  $i
}

# The wait ends with the next try that stays up: one `started` line for it, first after the `waiting` line at $From, then `kept` lines.
# Gives the started line's index, or -1.
function Wait-Up($KeeperProcess, [int]$From) {
  $started = Wait-LineAfter $From ' started ' $KeeperProcess 90
  Add-Check ($started -ge 0) 'The holder that stays up ends the wait with a started line' -Plants 'nb5-started-unsaid', 'nb6-wait-never-ends' -Why (Get-LogReason)
  if ($started -lt 0) { return -1 }
  [void](Wait-Until { @((Get-LinesAfter $started) | Where-Object { $_ -cmatch ' kept ' }).Count -ge 2 } 90 $KeeperProcess)
  $record = Read-Record
  $holderPid = if ($record) { [int]$record['pid'] } else { -1 }
  $after = Get-LinesAfter $From
  Add-Check ($after.Count -ge 1 -and (Test-LogLine $after[0] 'started' (Get-TestId 'a') (Get-TestAlias 'a') $holderPid)) 'The first line after the waiting line is started, for the lease, its alias and the recorded holder, before any kept' -Plants 'nb4-line-each-try', 'nb5-started-unsaid' -Why (Get-LogReason)
  $rest = @($after | Select-Object -Skip 1)
  Add-Check ($rest.Count -ge 2 -and @($rest | Where-Object { $_ -cnotmatch ($time + 'kept ') }).Count -eq 0) 'Only kept lines follow it' -Plants 'nb4-line-each-try' -Why (Get-LogReason)
  $started
}

  # N1. Every holder is given the variable, whatever the keeper's own environment holds.
  Invoke-NsCase 'N1' -Environment @{ AGENTSPACE_NO_START = '0' } {
    Write-Leases @((New-ReadyRecord 'a' $farFuture))
    $exit = Invoke-KeeperNs $now
    [void](Wait-Until { @(Get-ToldTries).Count -ge 1 } 60)
    $tries = @(Get-ToldTries)
    Add-Check ($exit -eq 0 -and $tries.Count -eq 1 -and $tries[0].Says -ceq 'yes') 'A one-pass run''s holder has AGENTSPACE_NO_START=1, though the run''s own environment holds 0' -Plants 'nb1-env-missing' -Why "Exit $exit; $($tries.Count) tries; the variable was 1: $(if ($tries.Count) { $tries[0].Says } else { '-' })." -Section 'streams-and-environment'
  }
  Invoke-NsCase 'N1' -Environment @{ AGENTSPACE_NO_START = '0' } {
    $p = Start-NsKeeper
    $started = Wait-LineAfter -1 ' started ' $p 90
    [void](Wait-Until { @(Get-ToldTries).Count -ge 1 } 60 $p)
    $tries = @(Get-ToldTries)
    $null = Read-Record
    Add-Check ($started -ge 0 -and $tries.Count -ge 1 -and @($tries | Where-Object { $_.Says -cne 'yes' }).Count -eq 0) 'A keeper''s holder has AGENTSPACE_NO_START=1, though the keeper''s own environment holds 0' -Plants 'nb1-env-missing' -Why "$($tries.Count) tries. $(Get-LogReason)" -Section 'streams-and-environment'
  }

  # N2. A host that stays down: one line, a try at every pass, and nothing else, whether the holder ends at once or after a second.
  foreach ($mode in 'refuse.txt', 'refuse-slow.txt') {
    $how = if ($mode -ceq 'refuse.txt') { 'at once' } else { 'after a second' }
    Invoke-NsCase 'N2' {
      Set-StandFile $mode
      # An interval of 5, so that the slow one has surely ended when the keeper looks: one seen alive ends the wait.
      $p = Start-NsKeeper -Interval 5
      $w = Wait-Waiting $p -Plants 'nb2-refusal-is-failure'
      if ($w -lt 0) { return }
      $atLine = Get-TryCount
      $more = Wait-Tries ($atLine + 4) $p
      $tries = @(Get-Tries)
      Add-Check $more "A holder that ends $how is tried at least 4 more times" -Plants 'nb2-refusal-is-failure', 'nb3-refusal-gets-grace' -Why "$($tries.Count) tries, $atLine of them when the waiting line was written. $(Get-LogReason)"
      $late = @(for ($i = 1; $i -lt $tries.Count; $i++) { $gap = ($tries[$i].At - $tries[$i - 1].At).TotalSeconds; if ($gap -gt $maxGap) { [Math]::Round($gap) } })
      Add-Check ($more -and $late.Count -eq 0) "No try of a holder that ends $how waits longer than the interval and a margin ($maxGap seconds), though the grace and the backoff are 60" -Plants 'nb2-refusal-is-failure', 'nb3-refusal-gets-grace' -Why "Waits of $($late -join ', ') seconds."
      $after = Get-LinesAfter $w
      Add-Check ($more -and $after.Count -eq 0) "While the host waits, a try of a holder that ends $how logs no line: no started, lost, failed, grace, backoff or second waiting" -Plants 'nb4-line-each-try' -Why "$($after.Count) lines. $(Get-LogReason)"
      $log = Read-LogLines
      Add-Check ((Get-WaitingCount) -eq 1) "There is one waiting line for the whole wait of a holder that ends $how" -Plants 'nb4-line-each-try' -Why (Get-LogReason)
      Add-Check (@($log | Where-Object { $_ -cmatch $holdOffLine }).Count -eq 0) "No grace and no backoff line is written for a holder that ends $how, the first included" -Plants 'nb2-refusal-is-failure', 'nb3-refusal-gets-grace' -Why (Get-LogReason)
      $told = @(Get-ToldTries)
      Add-Check ($told.Count -ge 1 -and @($told | Where-Object { $_.Says -cne 'yes' }).Count -eq 0) "Every try of a holder that ends $how is given AGENTSPACE_NO_START=1" -Plants 'nb1-env-missing' -Why "$(@($told | Where-Object { $_.Says -cne 'yes' }).Count) of $($told.Count) tries were not."
    }
  }

  # N3. The host comes up, and no refusal was counted.
  Invoke-NsCase 'N3' {
    Set-StandFile 'refuse.txt'
    $p = Start-NsKeeper -Grace 1 -Base 20 -Max 300
    $w = Wait-Waiting $p
    if ($w -lt 0) { return }
    [void](Wait-Tries ((Get-TryCount) + 2) $p)
    Remove-StandFile 'refuse.txt'
    $started = Wait-Up $p $w
    if ($started -lt 0) { return }
    Set-StandFile 'end.txt'
    $i = Wait-LineAfter $started $holdOffLine $p 90
    $line = Get-LineAt $i
    $m = [regex]::Match($line, $time + 'backoff seconds=(\d+) host=swimcoach\z')
    Add-Check ($m.Success -and [int]$m.Groups[1].Value -ge 18 -and [int]$m.Groups[1].Value -le 20) 'The refusals are no fast failures: a later one waits the backoff''s base of 20 seconds' -Plants 'nb2-refusal-is-failure' -Why "The line is '$line'."
  }

  # N4. A proven holder ends with another error, gets its grace, and the next try is refused: a new wait.
  Invoke-NsCase 'N4' {
    Set-StandFile 'refuse.txt'
    $p = Start-NsKeeper -Interval 3 -Grace 5 -Base 1 -Max 1 -FastFailure 5
    $w = Wait-Waiting $p
    if ($w -lt 0) { return }
    [void](Wait-Tries ((Get-TryCount) + 2) $p)
    Remove-StandFile 'refuse.txt'
    $started = Wait-Up $p $w
    if ($started -lt 0) { return }
    Start-Sleep -Seconds 8
    Set-StandFile 'refuse.txt'
    Set-StandFile 'end.txt'
    $w2 = Wait-LineAfter $started $waitingLine $p 90
    Add-Check ($w2 -ge 0) 'A refusal after the wait has ended begins a new wait, with a second waiting line' -Plants 'nb6-wait-never-ends' -Why (Get-LogReason)
    if ($w2 -lt 0) { return }
    # The refused try's own first line, started or failed, comes between them too.
    $between = @((Get-LinesAfter $started) | Where-Object { $_ -cnotmatch ($time + '(kept|lost|started|failed) ') })
    Add-Check ($between.Count -ge 2 -and $between[0] -cmatch ($time + 'grace seconds=\d+ host=swimcoach\z') -and $between[1] -cmatch $waitingLine) 'Between the two, the proven holder''s end has its grace line' -NoPlant 'no plant of the table takes the grace from a proven holder' -Why (Get-LogReason)
    $at = Get-TryCount
    $more = Wait-Tries ($at + 3) $p
    $after = Get-LinesAfter $w2
    Add-Check ($more -and $after.Count -eq 0 -and (Get-WaitingCount) -eq 2) 'The second wait logs no further line' -Plants 'nb4-line-each-try' -Why (Get-LogReason)
  }

  # N5. A try that ends for another reason while the host waits is handled as any other end.
  Invoke-NsCase 'N5' {
    Set-StandFile 'refuse.txt'
    $p = Start-NsKeeper -Grace 1 -Base 20 -Max 300
    $w = Wait-Waiting $p
    if ($w -lt 0) { return }
    [void](Wait-Tries ((Get-TryCount) + 2) $p)
    Set-StandFile 'other.txt'
    Remove-StandFile 'refuse.txt'
    $i = Wait-LineAfter $w $holdOffLine $p 90
    $line = Get-LineAt $i
    $m = [regex]::Match($line, $time + 'backoff seconds=(\d+) host=swimcoach\z')
    Add-Check ($m.Success -and [int]$m.Groups[1].Value -ge 18 -and [int]$m.Groups[1].Value -le 20) 'A holder that ends for another reason while the host waits gets the backoff of a first fast failure' -Plants 'nb6-wait-never-ends' -Why "The line is '$line'. $(Get-LogReason)"
    if ($i -lt 0) { return }
    $between = @(for ($k = $w + 1; $k -lt $i; $k++) { Get-LineAt $k })
    Add-Check (@($between | Where-Object { $_ -cnotmatch ($time + '(failed|started|lost) ') }).Count -eq 0) 'Before it there is at most that holder''s own failed, started or lost line' -NoPlant 'which of these a holder gets depends on when it is found gone' -Why (Get-LogReason)
  }

  # N6. The lease is released while the host waits.
  Invoke-NsCase 'N6' {
    Set-StandFile 'refuse.txt'
    $p = Start-NsKeeper
    $w = Wait-Waiting $p
    if ($w -lt 0) { return }
    [void](Wait-Tries ((Get-TryCount) + 1) $p)
    Write-Leases @((New-ReleasedRecord 'a' $farFuture))
    # A pass that began before the release MAY still start one try.
    Start-Sleep -Seconds 12
    $n1 = Get-TryCount
    $at = (Read-LogLines).Count - 1
    Start-Sleep -Seconds 12
    $n2 = Get-TryCount
    Add-Check ($n2 -eq $n1) 'No holder is started once the lease is released' -NoPlant 'no plant of the table starts a holder for a released lease' -Why "$n1 tries, then $n2."
    $after = Get-LinesAfter $w
    Add-Check (@($after | Where-Object { $_ -cnotmatch ($time + 'idle lease=- alias=- pid=- host=swimcoach\z') }).Count -eq 0) 'After the release only idle lines are logged: nothing more of the wait' -Plants 'nb4-line-each-try' -Why (Get-LogReason)
    Write-Leases @((New-ReadyRecord 'b' $farFuture))
    $w2 = Wait-LineAfter $at $waitingLine $p 90
    Add-Check ($w2 -ge 0) 'A later lease of the host that is refused begins a new wait, with a second waiting line' -Plants 'nb6-wait-never-ends' -Why (Get-LogReason)
  }

  # N7. A proven holder that ends for another reason has its grace, as before.
  Invoke-NsCase 'N7' {
    $p = Start-NsKeeper -Interval 1 -Grace 15 -Base 1 -Max 1 -FastFailure 5
    $started = Wait-LineAfter -1 ' started ' $p 90
    Add-Check ($started -ge 0) 'The keeper starts a holder for the ready lease' -NoPlant 'the case''s setup' -Why (Get-LogReason)
    if ($started -lt 0) { return }
    $null = Read-Record
    Start-Sleep -Seconds 10
    Set-StandFile 'end.txt'
    $i = Wait-LineAfter $started $holdOffLine $p 90
    $line = Get-LineAt $i
    $m = [regex]::Match($line, $time + 'grace seconds=(\d+) host=swimcoach\z')
    Add-Check ($m.Success -and [int]$m.Groups[1].Value -ge 13 -and [int]$m.Groups[1].Value -le 15) 'Its end has the line "grace seconds=15 host=swimcoach" less rounding' -NoPlant 'no plant of the table takes the grace from a proven holder' -Why "The line is '$line'."
    if ($i -lt 0) { return }
    $next = Wait-LineAfter $i ' started ' $p 90
    $gap = if ($next -ge 0) { ((Get-LogTime (Get-LineAt $next)) - (Get-LogTime (Get-LineAt $i))).TotalSeconds } else { -1 }
    Add-Check ($next -ge 0 -and $gap -ge 13) 'The next holder is started no sooner than the grace after that line' -NoPlant 'no plant of the table takes the grace from a proven holder' -Why "It was started $([Math]::Round($gap, 1)) seconds after."
    Add-Check ((Get-WaitingCount) -eq 0) 'No waiting line is written where no holder was refused' -NoPlant 'no plant of the table waits without a refusal' -Why (Get-LogReason)
  }

  # N8. A one-pass run has no such state.
  Invoke-NsCase 'N8' {
    Set-StandFile 'refuse.txt'
    Write-Leases @((New-ReadyRecord 'a' $farFuture))
    $exit = Invoke-KeeperNs $now
    $log = Read-LogLines
    # Whether the stand-in has ended when its start looks at it, once, is a matter of milliseconds (keeper.md, The handshake, step 7).
    $wantStarted = $time + 'started lease=' + [regex]::Escape((Get-TestId 'a')) + ' alias=' + [regex]::Escape((Get-TestAlias 'a')) + ' pid=\d+ host=swimcoach\z'
    $want = $time + 'failed lease=' + [regex]::Escape((Get-TestId 'a')) + ' alias=' + [regex]::Escape((Get-TestAlias 'a')) + ' pid=- host=swimcoach reason=The holder could not be started: The holder exited at once; see board-holder-ssh\.swimcoach\.log\.\z'
    Add-Check ($exit -eq 0 -and $log.Count -eq 1 -and ($log[0] -cmatch $want -or $log[0] -cmatch $wantStarted)) 'A one-pass run whose holder is refused at once exits 0 with one line, the failed one of a holder that exited at once or a started one, and no waiting line' -NoPlant 'a one-pass run has no waiting state to plant' -Why "Exit $exit. $(Get-LogReason)"
  }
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

if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status PASS }
else { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status FAIL -Reason "$leftBehind process(es) of this run were still running after the cleanup." }
$lp = Get-LogLineProblems
if ($lp.Checked -gt 0) { Write-ConformanceResult -Name "keeper.md#log-lines: Every line of swimcoach's host's turn and its hold-offs ends in host=swimcoach, and no skipped line carries a host= field (no plant: none of this file's plants edits the host field)" -Status $(if ($lp.Problems.Count) { 'FAIL' } else { 'PASS' }) -Reason (ConvertTo-ConformanceMasked ($lp.Problems -join ' ')) }
# The count line of D144 C11 (keeper-common.ps1, Write-CaseLeftoverCount), once, before the summary line.
Write-CaseLeftoverCount
Exit-ConformanceRun
